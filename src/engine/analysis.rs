use crate::{
    Settings, V, builds,
    live::{Live, time},
    notifications::Notices,
    storage::{self, Stats},
};
use std::collections::{BTreeSet, VecDeque};
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    #[default]
    Player,
    Practice,
    Spectator,
}
#[derive(Default)]
pub struct Analysis {
    pub aegis: Option<i64>,
    pub purchases: VecDeque<(i64, String)>,
    pub affordable: String,
    pub history: VecDeque<(i64, V)>,
    pub review: Vec<String>,
    pub notes: Notices,
    pub baseline: String,
    pub events: VecDeque<String>,
    seen: BTreeSet<String>,
    minute: Option<i64>,
    pub trigger: Option<String>,
    pub fight: bool,
    pub goal: String,
    pub practice_start: Option<(i64, i64)>,
    pub key: String,
    pub finished: bool,
    pub refresh_history: bool,
    pub disabled_deaths: usize,
}
fn ready(v: &V) -> String {
    v["items"]
        .as_object()
        .into_iter()
        .flat_map(|x| x.iter())
        .filter(|(k, x)| {
            matches!(
                k.as_str(),
                "slot0" | "slot1" | "slot2" | "slot3" | "slot4" | "slot5"
            ) && x["can_cast"] == true
                && x["cooldown"] == 0
        })
        .filter_map(|(_, x)| x["name"].as_str()?.strip_prefix("item_").map(builds::name))
        .collect::<Vec<_>>()
        .join(", ")
}
fn disabled(v: &V) -> String {
    [
        "stunned", "silenced", "hexed", "muted", "disarmed", "rooted", "break",
    ]
    .into_iter()
    .filter(|k| v["hero"][*k] == true)
    .collect::<Vec<_>>()
    .join(" ")
}
impl Analysis {
    pub fn observe(
        &mut self,
        v: &V,
        game: &mut Live,
        s: &Settings,
        db: Option<&rusqlite::Connection>,
    ) {
        if !self.key.is_empty()
            && !self.finished
            && let Some(db) = db
            && crate::mastery::outcome(db, &self.key, v).unwrap_or_default()
        {
            self.finished = true;
            self.refresh_history = true;
            self.minute = None;
        }
        let Some(t) = game.clock else { return };
        let h = &v["hero"];
        let stats = Stats::from(v);
        let hero = builds::hero(h["name"].as_str().unwrap_or(""));
        let old = self.history.back().map(|(_, p)| p);
        let recent_disable = self
            .history
            .iter()
            .rev()
            .take_while(|(at, _)| t - at < 6)
            .any(|(_, x)| !disabled(x).is_empty());
        self.fight = !disabled(v).is_empty()
            || self
                .history
                .iter()
                .rev()
                .take_while(|(at, _)| t - at <= 4)
                .any(|(_, p)| {
                    p["hero"]["health"]
                        .as_i64()
                        .zip(h["health"].as_i64())
                        .is_some_and(|(x, y)| x - y > 150)
                });
        if let Some(p) = old {
            let bag = builds::owned(p);
            for k in builds::owned(v) {
                if !bag.contains(&k) && builds::CATALOG[k][1].as_i64().unwrap_or(0) > 0 {
                    self.purchases.push_front((t, builds::name(k).into()));
                    self.purchases.truncate(30)
                }
            }
            if h["mana_percent"].as_i64().is_some_and(|mp| mp < 15)
                && p["hero"]["mana_percent"]
                    .as_i64()
                    .is_some_and(|mp| mp >= 15)
            {
                self.notes
                    .push(t, 1, "mana", "Check mana before the next rotation".into())
            }

            if p["hero"]["alive"] == true && h["alive"] == false {
                if recent_disable {
                    self.disabled_deaths += 1;
                }
                self.review = vec![format!("Death at {} · sampled last 30s", time(t))];
                for (at, x) in self.history.iter().filter(|(at, _)| t - at <= 30) {
                    let effects = disabled(x);
                    if (t - at) % 3 == 0 || !effects.is_empty() {
                        self.review.push(format!(
                            "−{}s   {} HP   {} mana   {effects}",
                            t - at,
                            x["hero"]["health"],
                            x["hero"]["mana"]
                        ))
                    }
                }
                if let Some((at, items)) = self
                    .history
                    .iter()
                    .rev()
                    .take_while(|(at, _)| t - at < 6)
                    .map(|(at, x)| (at, ready(x)))
                    .find(|(_, r)| !r.is_empty())
                {
                    self.review
                        .insert(1, format!("Ready at −{}s · {items}", t - at))
                }
                self.notes
                    .push(t, 3, "death", "Death review available in Review".into());
                self.trigger = Some("Review the death and suggest one adjustment".into())
            } else if p["hero"]["level"].as_i64() < h["level"].as_i64() && h["level"].is_number() {
                self.notes.push(
                    t,
                    1,
                    "level",
                    "Level gained · check skill choices in Live".into(),
                );
                self.trigger = Some("Suggest the next ability or talent".into())
            } else if let Some(k) = builds::owned(v).into_iter().find(|k| {
                !builds::owned(p).contains(k)
                    && builds::CATALOG[*k][1].as_i64().unwrap_or(0) >= 1800
            }) {
                self.trigger = Some(format!(
                    "New inventory item {}. Reassess the build.",
                    builds::name(k)
                ));
                self.notes
                    .push(t, 2, "item", format!("{} · build updated", builds::name(k)))
            }
        }
        if h["health_percent"]
            .as_i64()
            .is_some_and(|n| (1..25).contains(&n))
        {
            self.notes
                .push(t, 3, "hp", "Low health · disengage toward vision".into())
        }
        if t > 1500
            && h["buyback_cooldown"] == 0
            && let Some((cost, gold)) = h["buyback_cost"].as_i64().zip(v["player"]["gold"].as_i64())
            && (0..400).contains(&(gold - cost))
        {
            self.notes.push(
                t,
                2,
                "buyback",
                format!("Preserve buyback · {} spare gold", gold - cost),
            )
        }
        for event in v["events"].as_array().into_iter().flatten() {
            let Ok(event) = <crate::gsi::models::Event as serde::Deserialize>::deserialize(event)
            else {
                continue;
            };
            let kind = event.event_type;
            let id = format!("{kind}-{:?}", event.game_time);
            if !self.seen.insert(id) {
                continue;
            }
            let delay = v["map"]["game_time"]
                .as_i64()
                .zip(event.game_time)
                .map_or(0, |(now, at)| (now - at).max(0));
            let at = t - delay;
            self.events.push_front(format!("{} · {kind}", time(at)));
            self.events.truncate(20);
            if kind.eq_ignore_ascii_case("aegis_picked_up") {
                self.aegis = Some(at)
            }
            if kind.eq_ignore_ascii_case("aegis_denied") {
                self.aegis = None
            }
            if kind.eq_ignore_ascii_case("roshan_killed") && game.killed.is_none_or(|k| at > k + 30)
            {
                game.killed = Some(at);
                game.deaths += 1;
                if s.rosh {
                    self.notes
                        .push(at, 2, "rosh", "Roshan killed · estimate updated".into())
                }
            }
        }
        if s.rosh && self.aegis.is_some_and(|at| (270..275).contains(&(t - at))) {
            self.notes.push(
                t,
                2,
                "aegis",
                "Aegis · check remaining duration if unused".into(),
            )
        }
        if let Some((lo, _)) = game.window()
            && (lo - 45..lo - 40).contains(&t)
            && s.rosh
        {
            self.trigger = Some("Prepare for the estimated Roshan window".into())
        }
        if t >= 600 && t % 300 < 5 && s.role == "Core" && stats.lh > 0 && stats.lh < t / 15 {
            self.trigger = Some("Suggest a farm recovery plan".into())
        }
        if t >= 0 && !hero.is_empty() && v["player"]["last_hits"].is_number() {
            if self.key.is_empty() {
                self.key = match v["map"]["matchid"].to_string().trim_matches('"') {
                    "" | "0" | "null" => format!("local-{:?}", std::time::SystemTime::now()),
                    id => id.into(),
                }
            }
            if let Some((start, n)) = self.practice_start
                && t - start >= 60
            {
                self.goal = format!("Last-hit drill complete · {} last hits", stats.lh - n);
                self.practice_start = None
            }
            if let Some(db) = db {
                let result = (|| -> rusqlite::Result<()> {
                    if !self.finished && crate::mastery::outcome(db, &self.key, v)? {
                        self.finished = true;
                        self.minute = None;
                    }
                    for (_, item) in self.purchases.iter().take_while(|(at, _)| *at == t) {
                        if builds::key(item)
                            .is_some_and(|k| builds::CATALOG[k][1].as_i64().unwrap_or(0) >= 1500)
                        {
                            db.execute(
                                "INSERT OR IGNORE INTO timings VALUES(?,?,?,?)",
                                rusqlite::params![self.key, hero, item, t],
                            )?;
                        }
                    }
                    if old.is_some_and(|p| p["hero"]["alive"] == true) && h["alive"] == false {
                        let active = self
                            .review
                            .get(1)
                            .filter(|x| x.starts_with("Ready"))
                            .cloned()
                            .unwrap_or_default();
                        db.execute(
                            "INSERT OR IGNORE INTO falls VALUES(?,?,?,?,?)",
                            rusqlite::params![self.key, hero, t, active, recent_disable],
                        )?;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    self.baseline = e.to_string()
                }
            }
            if self.minute != Some(t / 60) {
                self.refresh_history = true;
                self.minute = Some(t / 60);
                if let Some(db) = db {
                    self.baseline =
                        storage::checkpoint(db, &self.key, hero, &s.role, t / 60, &stats)
                            .unwrap_or_else(|e| e.to_string())
                }
                if t < 660 && db.is_some() {
                    self.goal = if s.role == "Support" {
                        format!("10-minute challenge · {} / 3 assists", stats.assists)
                    } else {
                        format!("10-minute challenge · {} / 50 last hits", stats.lh)
                    }
                }
            }
        }
        if self.history.back().is_some_and(|(at, _)| *at == t) {
            self.history.pop_back();
        }
        let mut sample = serde_json::json!({});
        for k in ["hero", "items", "abilities"] {
            sample[k] = v[k].clone()
        }
        self.history.push_back((t, sample));
        while self.history.len() > 31 {
            self.history.pop_front();
        }
    }
}

#[test]
fn transition_and_duplicate_events() {
    use serde_json::json;
    let mut game = Live::default();
    let mut analysis = Analysis::default();
    let mut v = json!({"map":{"clock_time":300,"matchid":12,"game_time":400},"hero":{"alive":true,"health":400,"stunned":true},"items":{"slot0":{"name":"item_black_king_bar","can_cast":true,"cooldown":0}},"events":[{"event_type":"roshan_killed","game_time":399}]});
    game.update(&v);
    analysis.observe(&v, &mut game, &Settings::default(), None);
    v["hero"]["alive"] = json!(false);
    v["map"]["clock_time"] = json!(303);
    game.update(&v);
    analysis.observe(&v, &mut game, &Settings::default(), None);
    assert_eq!(game.deaths, 1);
    assert_eq!(game.killed, Some(299));
    let review = analysis.review.join(" ");
    assert!(review.contains("Black King Bar") && review.contains("stunned"));
}
