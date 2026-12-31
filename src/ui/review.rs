use crate::{
    engine::{analysis::Mode, farming, skills},
    *,
};
impl App {
    pub fn strip(&mut self, u: &mut eg::Ui) {
        let (mut a, e) = self.teams();
        let me = builds::hero(self.state["hero"]["name"].as_str().unwrap_or(""));
        if !me.is_empty() && !a.split(", ").any(|n| n == me) {
            a = format!("{me}, {a}")
        }
        u.horizontal(|u| {
            u.spacing_mut().item_spacing.x = 3.;
            for (label, list, color) in [("ALLY", a, M), ("FOE", e, GOLD)] {
                let label = if self.mode_kind == Mode::Spectator {
                    if label == "ALLY" { "RAD" } else { "DIRE" }
                } else {
                    label
                };
                u.colored_label(color, label);
                if list.is_empty() {
                    u.weak("—");
                }
                for n in list.split(", ").filter(|n| !n.is_empty()).take(5) {
                    self.icons.show(u, n, true)
                }
            }
        });
    }
    pub fn paths(&self) -> Vec<builds::Route> {
        let (a, e) = self.teams();
        let mut paths = builds::routes(&self.state, &self.plan, &self.settings.role, &a, &e);
        if self.analysis.disabled_deaths > 0 {
            paths.sort_by_key(|r| r.title != "Survive");
            if let Some(r) = paths.first_mut() {
                r.why += &format!(
                    " · {} deaths near disables, consider delaying the standard upgrade",
                    self.analysis.disabled_deaths
                )
            }
        }
        paths
    }
    pub fn paths_panel(&mut self, u: &mut eg::Ui) {
        let paths = self.paths();
        if let Some(r) = paths.first() {
            u.collapsing(format!("Why {} first?", r.items[0]), |u| {
                u.label(&r.why);
                u.label(format!(
                    "{} · {} gold remaining after owned parts · {} deaths observed in player stats",
                    self.settings.role, r.gap, self.state["player"]["deaths"]
                ));
                for tip in builds::advice(&self.teams().0, &self.teams().1, &self.settings.role) {
                    u.label(tip);
                }
            });
        }
        for r in paths {
            u.horizontal_wrapped(|u| {
                u.colored_label(M, r.title);
                for (i, n) in r.items.iter().enumerate() {
                    self.icons.show(u, n, false);
                    if i == 0 {
                        u.strong(n);
                    }
                }
                u.colored_label(GOLD, format!("{}g left", r.gap));
                if let Some(sec) = r.eta {
                    u.label(format!("~{}", live::time(sec)));
                }
            });
            u.weak(r.why);
        }
    }
    pub fn training(&mut self, u: &mut eg::Ui) {
        self.demo.show(u, &self.settings);
        u.separator();
        let st = storage::Stats::from(&self.state);
        u.colored_label(M, "PERSONAL PACE");
        u.label(format!(
            "LH {}  ·  GPM {}  ·  XPM {}  ·  Deaths {}",
            st.lh, st.gpm, st.xpm, st.deaths
        ));
        if self.db.is_none() {
            u.colored_label(GOLD, "Local history unavailable");
        }
        u.label(&self.analysis.baseline);
        if self.mode_kind == Mode::Player
            && let Some(db) = &self.db
        {
            u.colored_label(M, "MATCH REPORT & MASTERY");
            for (name, (games, wins, total)) in &self.pools.history {
                let rate = if *total > 0 {
                    format!(
                        "{:.0}% wins ({total} known)",
                        100. * *wins as f64 / *total as f64
                    )
                } else {
                    "outcomes unknown".into()
                };
                eg::CollapsingHeader::new(format!("{name} · {games} matches · {rate}"))
                    .default_open(*name == self.plan.hero)
                    .show(u, |u| {
                        for role in ["Core", "Support"] {
                            if let Ok(report) = mastery::summary(db, name, role, &self.analysis.key)
                            {
                                u.label(report);
                            }
                        }
                    });
            }
            u.collapsing("Hero records",|u|{
 if let Ok(mut query)=db.prepare("SELECT hero, count(*),sum(xp),max(gpm),max(lh) FROM (SELECT hero,game,max(score) xp,max(gpm) gpm,max(lh) lh FROM samples GROUP BY hero,game) GROUP BY hero ORDER BY sum(xp) DESC")
 && let Ok(rows)=query.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?))){
 for (name,games,xp,gpm,lh) in rows.flatten(){u.horizontal(|u|{self.icons.show(u,&name,true);u.label(format!("{name} · Lv {} · {games} games · best {gpm} GPM / {lh} LH",1+xp/500));});}
 }
 });
        }
        u.colored_label(GOLD, &self.analysis.goal);
        if self.mode_kind == Mode::Practice {
            let t = self.game.clock.unwrap_or(0);
            if u.button("Start 60-second last-hit drill").clicked() {
                self.analysis.practice_start = Some((t, st.lh))
            }
            if let Some((at, n)) = self.analysis.practice_start {
                u.label(format!(
                    "{} seconds remaining · {} last hits",
                    (at + 60 - t).max(0),
                    st.lh - n
                ));
                if t >= at + 60 {
                    self.analysis.goal = format!("Last-hit drill completed · {} LH", st.lh - n);
                    self.analysis.practice_start = None
                }
            }
        }
        u.separator();
        u.colored_label(M, "LATEST DEATH");
        if self.analysis.review.is_empty() {
            u.weak("Waiting for an observed death");
        }
        for x in &self.analysis.review {
            self.icons.item_line(u, x);
        }
        u.separator();
        u.colored_label(M, "INVENTORY CHANGES");
        for (t, n) in &self.analysis.purchases {
            u.horizontal(|u| {
                u.label(live::time(*t));
                self.icons.show(u, n, false);
                u.label(n);
            });
        }
        u.colored_label(M, "MATCH LOG");
        for (t, _, s) in &self.analysis.notes.log {
            u.label(format!("{} · {s}", live::time(*t)));
        }
        for x in &self.analysis.events {
            u.label(x);
        }
    }
    pub fn detail(&self, u: &mut eg::Ui) {
        u.colored_label(M, "SKILL & TALENT PRIORITY");
        for line in skills::guide(&self.state, &self.settings.role, !self.game.risk.is_empty()) {
            u.label(line);
        }
        u.weak("Heuristic · preferred talent first. Check trainability in game.");
        u.separator();
        u.colored_label(M, "FARM ROUTE");
        for x in farming::route(&self.state, &self.settings, !self.game.risk.is_empty()) {
            u.label(x);
        }
    }
    pub fn spectator(&mut self, u: &mut eg::Ui) {
        u.colored_label(M, "SPECTATOR / REPLAY  ·  OBSERVER FEED");
        for (team, color) in [("team2", M), ("team3", GOLD)] {
            let mut total = 0;
            for (id, h) in self.state["hero"][team].as_object().into_iter().flatten() {
                let p = &self.state["player"][team][id];
                let name = builds::hero(h["name"].as_str().unwrap_or(""));
                if name.is_empty() {
                    continue;
                }
                total += p["net_worth"].as_i64().unwrap_or(0);
                u.horizontal_wrapped(|u| {
                    self.icons.show(u, name, true);
                    u.colored_label(color, name);
                    u.label(format!(
                        "{} / {} / {}   NW {}",
                        p["kills"], p["deaths"], p["assists"], p["net_worth"]
                    ));
                    for item in self.state["items"][team][id]
                        .as_object()
                        .into_iter()
                        .flat_map(|x| x.values())
                    {
                        if let Some(n) = item["name"].as_str().and_then(|n| n.strip_prefix("item_"))
                        {
                            self.icons.show(u, builds::name(n), false)
                        }
                    }
                });
            }
            u.colored_label(color, format!("{team} · observed net worth {total}"));
            let mut counts = std::collections::BTreeMap::new();
            for k in builds::utility(&self.state, team) {
                *counts.entry(k).or_insert(0) += 1;
            }
            for (k, n) in counts {
                if n > 1 {
                    u.colored_label(
                        GOLD,
                        format!("Check overlapping team utility · {n} × {}", builds::name(k)),
                    );
                }
            }
        }
    }
}
