use crate::*;
use serde_json::json;
#[derive(Default)]
pub struct Plan {
    pub hero: String,
    pub allies: String,
    pub enemies: String,
    pub loaded: u64,
    pub items: Vec<String>,
    pub note: String,
    pub follow: bool,
}
pub fn lineup(manual: &str, observed: &std::collections::BTreeSet<String>) -> Vec<String> {
    let mut names: Vec<_> = observed.iter().cloned().collect();
    for pick in manual.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(pick)) {
            names.push(pick.to_owned());
        }
    }
    names
}

impl App {
    pub fn teams(&self) -> (String, String) {
        (
            lineup(&self.plan.allies, &self.game.allies).join(", "),
            lineup(&self.plan.enemies, &self.game.enemies).join(", "),
        )
    }
    pub fn build_panel(&mut self, u: &mut eg::Ui) {
        u.horizontal(|u| {
            u.colored_label(M, "HERO BUILD");
            u.checkbox(&mut self.plan.follow, "Follow GSI");
            u.selectable_value(&mut self.settings.role, "Core".into(), "Core");
            u.selectable_value(&mut self.settings.role, "Support".into(), "Support");
        });
        u.horizontal(|u| {
            if u.add(
                eg::TextEdit::singleline(&mut self.plan.hero)
                    .hint_text("Hero name")
                    .desired_width(175.),
            )
            .changed()
            {
                self.plan.follow = false
            }
            let list = builds::roster();
            let query = self.plan.hero.to_lowercase();
            eg::ComboBox::from_id_salt("heroes")
                .selected_text("Pick hero")
                .show_ui(u, |u| {
                    for (_, n) in &list {
                        if (self.plan.follow || n.to_lowercase().contains(&query))
                            && u.selectable_label(false, *n).clicked()
                        {
                            self.plan.hero = n.to_string();
                            self.plan.follow = false
                        }
                    }
                });
            if let Some((id, _)) = list
                .iter()
                .find(|h| h.1.eq_ignore_ascii_case(self.plan.hero.trim()))
            {
                let id = *id;
                if u.button("Refresh").clicked() || self.plan.loaded != id {
                    self.plan.loaded = id;
                    self.plan.items.clear();
                    self.plan.note = "Loading OpenDota…".into();
                    spawn(self.tx.clone(), move || Msg::Build(id, builds::popular(id)))
                }
            } else {
                self.plan.loaded = 0;
                self.plan.items.clear();
                self.plan.note = "Select a hero to load popular purchases.".into()
            }
        });
        self.paths_panel(u);
        u.label(R::new(&self.plan.note).weak());
        for line in &self.plan.items {
            self.icons.item_line(u, line);
        }
        u.separator();
        u.colored_label(M, "LINEUPS   /   ADD NAMES SEPARATED BY COMMAS");
        eg::Grid::new("lineups").max_col_width(340.).show(u, |u| {
            for (label, value) in [
                ("Allies", &mut self.plan.allies),
                ("Enemies", &mut self.plan.enemies),
            ] {
                u.label(label);
                u.add(eg::TextEdit::singleline(value).desired_width(340.));
                u.end_row()
            }
        });
        let (a, e) = self.teams();
        u.label(format!("Including GSI   •   Allies {a}   /   Enemies {e}"));
        let tips = builds::advice(&a, &e, &self.settings.role);
        if tips.is_empty() {
            u.label("No specific rule matched. Use the threat guide below or ask Coach.");
        }
        for tip in tips {
            self.icons.item_line(u, &tip);
        }
        u.separator();
    }
    pub fn live_panel(&mut self, u: &mut eg::Ui, live: bool) {
        u.colored_label(M, "NEXT ROTATION");
        if live {
            let p = &self.state["player"];
            u.label(format!(
                "Gold {}   /   LH {}   /   KDA {}–{}–{}",
                p["gold"], p["last_hits"], p["kills"], p["deaths"], p["assists"]
            ));
            u.label(format!(
                "Enemy markers   •   {}",
                self.game
                    .visible
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        } else {
            u.label("Waiting for GSI. Start a match to enable reminders.");
        }
        if let Some(t) = self.game.clock.filter(|t| live && *t >= 0) {
            u.label(format!(
                "River {}    Bounty {}    Pull ~:{}",
                live::time((t / 120 + 1) * 120),
                live::time((t / 180 + 1) * 180),
                self.settings.pull
            ));
            u.horizontal(|u| {
                if u.button("Roshan killed now").clicked() {
                    self.game.killed = Some(t);
                    self.game.deaths += 1;
                }
                if u.button("Reset").clicked() {
                    self.game.killed = None;
                    self.game.deaths = 0
                }
            });
            if self.game.killed.is_some() {
                u.add(eg::Slider::new(&mut self.game.deaths, 1..=8).text("Kill number"));
                if let Some((lo, hi)) = self.game.window() {
                    u.colored_label(
                        GOLD,
                        format!("Estimated window {} – {}", live::time(lo), live::time(hi)),
                    );
                }
            }
        }
        u.separator();
        if !live {
            return;
        }
        u.horizontal_wrapped(|u| {
            for k in builds::owned(&self.state) {
                self.icons.show(u, builds::name(k), false)
            }
        });

        self.detail(u);
        u.colored_label(M, "STACK PRACTICE");
        u.label("Check the spawn box with Alt. Draw aggro near the configured second and lead all neutrals outside the box through :00. Adjust for terrain, move speed and ranged attacks.");
    }
    pub fn context(&self, live: bool) -> String {
        let (a, e) = self.teams();
        let current = if live {
            live::snapshot(&self.state)
        } else {
            V::Null
        };
        json!({
            "previous_drafts_newest_first": self.db.as_ref()
                .and_then(|db| storage::previous_drafts(db, &self.game.match_id).ok())
                .unwrap_or_default(),
            "recent_turns":self.chat.turns,"inventory_changes":self.analysis.purchases,
            "challenge":self.analysis.goal,

            "live":current,"mode":format!("{:?}",self.mode_kind),
 "routes":live.then(||self.paths()),
 "skill_guide":live.then(||engine::skills::guide(&self.state,&self.settings.role,!self.game.risk.is_empty())),
 "farm":live.then(||engine::farming::route(&self.state,&self.settings,!self.game.risk.is_empty())),
 "last_death":self.analysis.review,"event_history":self.analysis.events,
 "benchmark":self.analysis.baseline,"recent_cues":self.analysis.notes.log,

            "role":self.settings.role,
            "build_hero":self.plan.hero,
            "popular_purchases":self.plan.items,
            "allies_observed_or_entered":a,
            "current_enemy_heroes":lineup(&self.plan.enemies, &self.game.enemies),
            "advice":builds::advice(&a,&e,&self.settings.role),
            "visible_enemy_markers":live.then_some(&self.game.visible),
            "roshan_estimate_seconds":live.then(||self.game.window()),
            "patch_label":self.patch,
            "manual_threat_if_selected":self.selected.then_some(RULES[self.rule].0)
        })
        .to_string()
    }
}
impl App {
    pub fn threats(&mut self, u: &mut eg::Ui, live: bool) {
        let (_, examples, picks, item, tip) = RULES[self.rule];
        if self.tab == 1 {
            self.build_panel(u)
        } else {
            u.label("Enter draft picks separated by commas");
            for (n, v) in [
                ("Allies", &mut self.plan.allies),
                ("Enemies", &mut self.plan.enemies),
            ] {
                u.horizontal(|u| {
                    u.label(n);
                    u.text_edit_singleline(v);
                });
            }
            self.draft_panel(u);
            u.separator();
        }
        u.label(
            R::new("ENEMY THREAT    /    SELECT ONE")
                .monospace()
                .color(M),
        );
        u.add_space(5.);
        eg::Grid::new("choices").spacing([8., 6.]).show(u, |u| {
            for (i, r) in RULES.iter().enumerate() {
                if u.add_sized([221., 28.], eg::Button::new(r.0).selected(i == self.rule))
                    .clicked()
                {
                    self.rule = i;
                    self.selected = true;
                }
                if i % 2 == 1 {
                    u.end_row()
                }
            }
        });
        u.add_space(10.);
        u.label(R::new(format!("Watch for   •   {examples}")).weak());
        u.add_space(7.);
        u.separator();
        u.add_space(7.);
        let (title, main, other) = if self.tab == 0 {
            ("COUNTER PICKS", picks, item)
        } else {
            ("COUNTER ITEM", item, picks)
        };
        u.colored_label(M, title);
        u.horizontal(|u| {
            self.icons.show(u, item, false);
            for p in picks.split(" / ") {
                self.icons.show(u, p, true);
            }
        });
        u.label(R::new(main).size(23.).strong());
        u.colored_label(GOLD, other);
        u.label(tip);
        if self.tab == 1 && live {
            self.icons.item_line(
                u,
                &builds::owned(&self.state)
                    .into_iter()
                    .map(builds::name)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
    }
    pub fn meta_panel(&mut self, u: &mut eg::Ui) {
        u.horizontal(|u| {
            if u.button("Refresh stats").clicked() {
                self.refresh()
            }
            u.label(format!("Valve patch   {}", self.patch));
        });
        u.label("OpenDota  /  Rolling pubs across patches · 10k+ picks");
        u.add(
            eg::TextEdit::singleline(&mut self.filter)
                .hint_text("Filter by hero or role")
                .desired_width(435.),
        );
        u.separator();
        for h in &self.heroes {
            let n = h["localized_name"].as_str().unwrap_or("?");
            if !format!("{n} {}", h["roles"])
                .to_lowercase()
                .contains(&self.filter.to_lowercase())
            {
                continue;
            }
            let (w, p) = stats(h);
            u.horizontal(|u| {
                u.add_sized([162., 24.], eg::Label::new(n));
                u.add(
                    eg::ProgressBar::new(((w as f32 - 40.) / 20.).clamp(0., 1.))
                        .desired_width(106.)
                        .fill(M),
                );
                u.colored_label(M, format!("{w:.1}%"));
                u.label(format!("{}k picks", p / 1000));
            });
        }
    }
    pub fn coach_panel(&mut self, u: &mut eg::Ui, live: bool) {
        u.colored_label(M, "MATCH QUESTION");
        if u.button("Clear conversation").clicked() {
            self.chat.turns.clear();
            self.chat.last.clear();
        }
        u.checkbox(
            &mut self.settings.auto,
            "Auto-coach · send match context on events + 2 min",
        );
        u.label(format!(
            "Provider   {}   /   {}",
            self.settings.base, self.settings.model
        ));
        u.label("Send shares your question and match context with the configured provider.");
        u.collapsing("Preview match context", |u| {
            u.label(self.context(live));
        });
        u.horizontal(|u| {
            for (label, prompt) in [
                ("Next item", "What should I buy next and why?"),
                ("Rotation", "What is my next safe rotation?"),
                ("Teamfight", "How should I approach the next fight?"),
            ] {
                if u.button(label).clicked() {
                    self.q = prompt.into()
                }
            }
        });
        u.add(
            eg::TextEdit::multiline(&mut self.q)
                .desired_width(437.)
                .desired_rows(3)
                .hint_text("What should I buy next as a position 4?"),
        );
        u.add_enabled_ui(!self.busy, |u| {
            u.horizontal(|u| {
                if u.button("Record 5s").clicked() {
                    self.busy = true;
                    self.audio.silence();
                    self.chat.recording = true;
                    self.chat.started = Some(Instant::now());
                    self.a = "Listening…".into();
                    let cfg = self.settings.clone();
                    let epoch = self.epoch;
                    self.audio.start(self.tx.clone(), epoch, cfg, false);
                }
                if u.add_enabled(!self.q.trim().is_empty(), eg::Button::new("Send"))
                    .clicked()
                {
                    self.next_tip = self.game.clock.unwrap_or_default() + 120;
                    let context = self.context(live);
                    let q = self.q.clone();
                    self.busy = true;
                    self.a = "Thinking…".into();
                    self.ask(context, q)
                }
                u.checkbox(&mut self.settings.speak, "Speak answer");
            });
        });
        u.separator();
        self.icons.item_line(u, &self.a);
    }
}

#[test]
fn enemy_memory_combines_draft_markers_and_manual_picks() {
    let mut game = live::Live::default();
    let draft = json!({"team2":{"pick0_id":"1","ban0_id":2,"pick0_class":2},"team3":{"pick0_name":"npc_dota_hero_axe"}});
    game.update(&json!({"map":{"matchid":100},"player":{"team_name":"dire"},"draft":draft}));
    assert_eq!(lineup("", &game.enemies), ["Anti-Mage"]);
    assert!(game.visible.is_empty());
    game.update(&json!({"map":{"matchid":100},"player":{"team":3},"minimap":{"m":{"team":2,"unitname":"npc_dota_hero_riki"}}}));
    assert!(game.visible.contains("Riki"));
    game.update(&json!({"map":{"matchid":100},"minimap":{}}));
    assert!(game.visible.is_empty());
    assert_eq!(
        lineup("riki, Lina", &game.enemies),
        ["Anti-Mage", "Riki", "Lina"]
    );
    assert!(game.update(&json!({"map":{"matchid":101},"player":{"team":2},"draft":draft})));
    assert_eq!(lineup("", &game.enemies), ["Axe"]);
}

impl App {
    fn draft_panel(&mut self, u: &mut eg::Ui) {
        let pools = &mut self.pools;
        let mut changed = false;
        u.horizontal_wrapped(|u| {
            for (position, label, _) in draft::POSITIONS {
                changed |= u
                    .selectable_value(&mut pools.position, position, label)
                    .changed();
            }
        });
        let pool = &mut pools.heroes[pools.position as usize];
        eg::CollapsingHeader::new(format!("Edit my pool ({})", pool.len()))
            .id_salt("pool editor")
            .show(u, |u| {
                u.add(eg::TextEdit::singleline(&mut pools.search).hint_text("Search all heroes"));
                let query = pools.search.trim().to_lowercase();
                eg::ScrollArea::vertical()
                    .id_salt("pool list")
                    .max_height(130.)
                    .show(u, |u| {
                        u.horizontal_wrapped(|u| {
                            for (_, name) in builds::roster() {
                                if !name.to_lowercase().contains(&query) {
                                    continue;
                                }
                                let selected = pool.contains(name);
                                if u.selectable_label(selected, name).clicked() {
                                    if selected {
                                        pool.remove(name);
                                    } else {
                                        pool.insert(name.into());
                                    }
                                    changed = true;
                                }
                            }
                        });
                    });
            });
        if !pools.error.is_empty() {
            u.colored_label(GOLD, &pools.error);
        }
        let allies = lineup(&self.plan.allies, &self.game.allies);
        let mut unavailable = self.game.bans.clone();
        let me = builds::hero(self.state["hero"]["name"].as_str().unwrap_or_default());
        if !me.is_empty() {
            unavailable.insert(me.into());
        }
        let enemies = lineup(&self.plan.enemies, &self.game.enemies);
        let mut picks = draft::rank(pools, &allies, &enemies, &unavailable);
        u.separator();
        if allies.is_empty() && enemies.is_empty() {
            u.label("Waiting for live picks. Add hero names above to try a draft.");
        }
        draft::enrich(&mut picks, pools, &allies, &enemies);
        u.label(format!(
            "No tagged coverage · {}",
            draft::gaps(&allies).join(", ")
        ));
        if !self.heroes.is_empty() && self.patch != draft::DATA.patch {
            u.colored_label(
                GOLD,
                "Patch differs from bundled rules · verify matchups and prices",
            );
        }
        u.weak(format!(
            "Partial tags · rules {} · {} · coverage counts known enemy interactions",
            draft::DATA.patch,
            if self.patch.is_empty() {
                "check Meta for current patch"
            } else {
                &self.patch
            }
        ));
        if u.add_enabled(
            !enemies.is_empty() && pools.note != "Loading…",
            eg::Button::new("Fetch OpenDota matchups"),
        )
        .clicked()
        {
            pools.note = "Loading…".into();
            spawn(self.tx.clone(), move || {
                Msg::Matchups(draft::matchups(enemies))
            });
        }
        u.small(&pools.note);
        u.collapsing("Compare picks & set familiarity", |u| {
            for (i, n) in pools.compare.iter_mut().enumerate() {
                u.horizontal(|u| {
                    eg::ComboBox::from_id_salt(("compare", i))
                        .selected_text(if n.is_empty() {
                            "Choose hero"
                        } else {
                            n.as_str()
                        })
                        .show_ui(u, |u| {
                            for p in &picks {
                                u.selectable_value(n, p.name.into(), p.name);
                            }
                        });
                    if !n.is_empty() {
                        let tag = pools.comfort.entry(n.clone()).or_default();
                        eg::ComboBox::from_id_salt(("comfort", i))
                            .selected_text(tag.as_str())
                            .show_ui(u, |u| {
                                for s in ["Comfort", "Learning", "Experimental", ""] {
                                    changed |= u
                                        .selectable_value(
                                            tag,
                                            s.into(),
                                            if s.is_empty() { "Unset" } else { s },
                                        )
                                        .changed();
                                }
                            });
                    }
                });
                if let Some(p) = picks.iter().find(|p| p.name == n) {
                    u.label(format!("{:+} · {}", p.score, p.reasons.join(" · ")));
                }
            }
        });
        if changed {
            pools.save()
        }
        for personal in [true, false] {
            let available: Vec<_> = picks
                .iter()
                .filter(|p| {
                    if personal {
                        p.personal
                    } else {
                        p.standard && p.score > 0
                    }
                })
                .collect();
            u.colored_label(
                if personal { GOLD } else { M },
                if personal { "MY POOL" } else { "ROLE PICKS" },
            );
            if available.is_empty() {
                u.weak(if personal {
                    if pools.heroes[pools.position as usize].is_empty() {
                        "Add heroes to compare your picks."
                    } else {
                        "No pool heroes available."
                    }
                } else {
                    "No clear role advantage yet."
                });
            }
            for pick in available.iter().take(3) {
                u.horizontal_wrapped(|u| {
                    u.strong(format!("{}  {:+}", pick.name, pick.score));
                    if pick.reasons.is_empty() {
                        u.weak("No known interaction");
                    }
                    for reason in &pick.reasons {
                        u.label(reason);
                    }
                });
            }
            if personal && available.len() > 3 {
                u.collapsing("Rest of my pool", |u| {
                    for p in &available[3..] {
                        u.label(format!(
                            "{}  {:+}   {}",
                            p.name,
                            p.score,
                            p.reasons.join("  ")
                        ));
                    }
                });
            }
        }
        u.weak("Local rules · +3 counter · −3 risk · +2 ally combo");
    }
}
