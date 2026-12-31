use crate::{Settings, builds::hero};
use serde_json::{Value as V, json};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Live {
    pub bans: BTreeSet<String>,
    pub allies: BTreeSet<String>,
    pub enemies: BTreeSet<String>,
    pub visible: BTreeSet<String>,
    pub clock: Option<i64>,
    pub killed: Option<i64>,
    pub deaths: i64,
    pub risk: String,
    missing: Option<i64>,
    pub match_id: String,
}
pub fn team(v: &V) -> Option<bool> {
    match v.as_str().unwrap_or("").to_ascii_lowercase().as_str() {
        "radiant" | "team2" | "goodguys" | "2" => Some(true),
        "dire" | "team3" | "badguys" | "3" => Some(false),
        _ => match v.as_u64() {
            Some(2) => Some(true),
            Some(3) => Some(false),
            _ => None,
        },
    }
}
pub fn time(t: i64) -> String {
    format!("{:02}:{:02}", t / 60, t % 60)
}
impl Live {
    pub fn update(&mut self, v: &V) -> bool {
        let t = v["map"]["clock_time"].as_i64();
        let id = v["map"]["matchid"].to_string().trim_matches('"').to_owned();
        let valid = !matches!(id.as_str(), "0" | "null" | "");
        let reset =
            (!self.match_id.is_empty() && id != self.match_id && valid && self.match_id != "null")
                || self.clock.zip(t).is_some_and(|(a, b)| b < a - 10);
        if reset {
            *self = Self::default()
        }
        if valid {
            self.match_id = id;
        }
        self.clock = t;
        let prev = std::mem::take(&mut self.visible);
        self.risk.clear();
        crate::gsi::bans(v, self);
        let Some(side) = team(&v["player"]["team_name"]).or_else(|| team(&v["player"]["team"]))
        else {
            return reset;
        };
        // A pick establishes roster membership even without a current map marker.
        let (ours, theirs) = if side {
            ("team2", "team3")
        } else {
            ("team3", "team2")
        };
        crate::gsi::picks(&v["draft"][ours], &mut self.allies);
        crate::gsi::picks(&v["draft"][theirs], &mut self.enemies);
        let Some(map) = v["minimap"].as_object() else {
            return reset;
        };
        let me = v["hero"]["name"].as_str().unwrap_or("");
        let mut nearby = BTreeSet::new();
        for m in map.values() {
            let Ok(marker) = <crate::gsi::models::Marker as serde::Deserialize>::deserialize(m)
            else {
                continue;
            };
            let raw = marker.unitname;
            let name = hero(raw);
            if raw == me || name.is_empty() {
                continue;
            }
            let Some(s) = team(&m["team"]) else { continue };
            if s == side {
                self.allies.insert(name.into());
                continue;
            }
            self.enemies.insert(name.into());
            self.visible.insert(name.into());
            if let (Some(x), Some(y), Some(a), Some(b)) = (
                marker.xpos,
                marker.ypos,
                v["hero"]["xpos"].as_f64(),
                v["hero"]["ypos"].as_f64(),
            ) && (x - a).hypot(y - b) < 2200.
            {
                nearby.insert(name);
            }
        }
        if prev.difference(&self.visible).count() >= 2 && !map.is_empty() {
            self.missing = t
        }
        if nearby.len() >= 2 {
            self.risk = format!("{} enemies nearby · retreat toward cover", nearby.len())
        } else if self
            .missing
            .zip(t)
            .is_some_and(|(a, b)| (0..10).contains(&(b - a)))
        {
            self.risk = "Multiple markers lost · check lanes before pushing".into()
        }
        reset
    }
    pub fn window(&self) -> Option<(i64, i64)> {
        let start = self.killed? + (9 - self.deaths).max(5) * 60;
        Some((start, start + 180))
    }
    pub fn alerts(&self, s: &Settings) -> Vec<String> {
        let mut a = vec![];
        let Some(t) = self.clock.filter(|t| *t >= 0) else {
            return a;
        };
        if s.danger && !self.risk.is_empty() {
            a.push(self.risk.clone())
        }
        if s.rosh
            && let Some((lo, hi)) = self.window()
        {
            if (lo - 30..lo + 10).contains(&t) {
                a.push(format!("Scout Roshan · possible from {}", time(lo)))
            }
            if (hi..hi + 12).contains(&t) {
                a.push("Roshan estimate elapsed · verify pit".into())
            }
        }
        if s.runes {
            for (period, title) in [(120, "River"), (180, "Bounty")] {
                let d = period - t % period;
                if d <= s.lead {
                    let label = if period == 120 {
                        if t + d < 360 { "Water" } else { "Power" }
                    } else {
                        title
                    };
                    a.push(format!("{label} rune in {d}s"))
                }
            }
        }
        if s.stack && t >= 60 && (s.pull - 6..=s.pull).contains(&(t % 60)) {
            a.push(format!("Stack · pull near :{} (camp varies)", s.pull))
        }
        a
    }
    pub fn farm(&self, s: &Settings) -> &'static str {
        if !self.risk.is_empty() {
            return "Leave the exposed lane. Farm behind your nearest defended tower and keep TP ready.";
        }
        if s.role == "Support" {
            return "Give the core the wave. Stack a nearby camp, ward the approach and return before the next contest.";
        }
        match self.clock.unwrap_or(0) {
            ..=480 => {
                "Secure lane last hits first. After pushing, take the nearest safe small camp and return for the next wave."
            }
            481..=1200 => {
                "Push one safe wave, clear adjacent camps toward your team, then reassess vision before returning."
            }
            _ => {
                "Farm toward the next objective. Clear a protected wave, take ancients if efficient and keep buyback in mind."
            }
        }
    }
}
pub fn snapshot(v: &V) -> V {
    let mut out = json!({});
    for (group, fields) in [
        (
            "map",
            "clock_time game_state win_team radiant_score dire_score paused daytime",
        ),
        (
            "hero",
            "name level health max_health mana max_mana alive respawn_seconds buyback_cost buyback_cooldown stunned silenced muted disarmed hexed rooted aghanims_scepter aghanims_shard xp health_percent mana_percent talent_0 talent_1 talent_2 talent_3 talent_4 talent_5 talent_6 talent_7",
        ),
        (
            "player",
            "team_name gold kills deaths assists last_hits denies gpm xpm gold_reliable gold_unreliable gold_from_hero_kills gold_from_creep_kills gold_from_income gold_from_shared",
        ),
    ] {
        for k in fields.split_whitespace() {
            if let Some(value) = v[group].get(k)
                && !value.is_object()
                && !value.is_array()
            {
                out[group][k] = value.clone()
            }
        }
    }
    out["items"]=json!(v["items"].as_object().into_iter().flat_map(|m|m.values()).filter(|x|x["name"].is_string()&&x["name"]!="empty").map(|x|json!({"item":x["name"],"cooldown":x["cooldown"],"charges":x["charges"],"ready":x["can_cast"]})).collect::<Vec<_>>());
    out["abilities"] = json!(
        v["abilities"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter(|a| a["level"].as_i64().unwrap_or_default() > 0)
            .map(|a| json!([a["name"], a["level"], a["cooldown"]]))
            .collect::<Vec<_>>()
    );
    out
}
#[test]
fn timings() {
    let mut l = Live {
        clock: Some(350),
        ..Default::default()
    };
    let s = Settings::default();
    assert_eq!(l.alerts(&s).len(), 3);
    l.killed = Some(350);
    l.deaths = 1;
    assert_eq!(l.window(), Some((830, 1010)));
    l.update(&json!({"map":{"clock_time":0}}));
    assert!(l.window().is_none());
}
#[test]
fn markers() {
    let mut l = Live::default();
    let v = json!({"map":{"clock_time":200},"hero":{"xpos":10,"ypos":20},"player":{"steamid":"private","team_name":"radiant"},"minimap":{"a":{"team":3,"unitname":"npc_dota_hero_axe","xpos":1,"ypos":2},"b":{"team":"dire","unitname":"npc_dota_hero_riki","xpos":20,"ypos":50}}});
    l.update(&v);
    assert!(!l.risk.is_empty());
    assert!(!snapshot(&v).to_string().contains("private"));
}
#[test]
fn remembered_until_new_match() {
    let mut g = Live::default();
    let mut v = json!({"map":{"matchid":123,"clock_time":24},"player":{"team_name":"radiant"},"minimap":{"m":{"team":3,"unitname":"npc_dota_hero_riki"}}});
    g.update(&v);
    v["minimap"] = json!({});
    v["map"]["matchid"] = V::Null;
    g.update(&v);
    assert!(g.enemies.contains("Riki") && g.visible.is_empty());
    v["map"]["matchid"] = json!("124");
    assert!(g.update(&v));
    assert!(g.enemies.is_empty())
}
