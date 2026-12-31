use crate::*;
impl App {
    pub fn draw_notifications(&mut self, c: &eg::Context) {
        let live = self.last.is_some_and(|t| t.elapsed().as_secs() < 15);
        let quiet = self.analysis.fight
            || self
                .game
                .clock
                .is_some_and(|t| self.settings.quiet > 0 && t < self.settings.quiet);
        let mut alerts = if live && !quiet {
            self.game.alerts(&self.settings)
        } else {
            vec![]
        };
        if self.settings.cues
            && live
            && let Some(text) = self
                .analysis
                .notes
                .current(self.game.clock.unwrap_or(0), quiet)
        {
            alerts.insert(0, text.to_owned())
        }
        if self.analysis.fight {
            alerts.truncate(1)
        }
        if self.stop.is_some() {
            alerts.insert(
                0,
                format!("Listening · release {}", self.settings.hotkeys.0[0]),
            )
        }
        #[cfg(windows)]
        {
            let _ = c;
            if let Err(e) = self.notifications.show(alerts) {
                self.err = format!("Notifications failed · {e}");
            }
        }
        #[cfg(not(windows))]
        {
            if alerts.is_empty() {
                return;
            }
            let screen = c
                .input(|i| i.viewport().monitor_size)
                .unwrap_or(eg::vec2(1280., 720.));
            let width = screen.x.min(620.);
            let window = eg::ViewportBuilder::default()
                .with_title("Yava notifications")
                .with_decorations(false)
                .with_transparent(true)
                .with_active(false)
                .with_taskbar(false)
                .with_always_on_top()
                .with_mouse_passthrough(true)
                .with_position([(screen.x - width) / 2., screen.y * 0.10])
                .with_inner_size([width, 320.]);
            c.show_viewport_immediate(
                eg::ViewportId::from_hash_of("notifications"),
                window,
                |ctx, _| paint_notifications(ctx, &alerts),
            );
        }
    }

    pub fn draw(&mut self, u: &mut eg::Ui) {
        let live = self.last.is_some_and(|t| t.elapsed().as_secs() < 15);
        let label = if live {
            status(&self.state)
        } else {
            "GSI WAITING".into()
        };
        let (name, _, _, item, _) = RULES[self.rule];
        let menu = self.mode == Overlay::Menu;
        let moving = self.mode == Overlay::Moving;
        u.horizontal(|u| {
            let width = u.available_width() - if menu { 130. } else { 0. };
            let (rect, drag) = u.allocate_exact_size(eg::vec2(width, 28.), eg::Sense::drag());
            if menu || moving {
                for x in [3., 8.] {
                    for y in [-5., 0., 5.] {
                        u.painter()
                            .circle_filled(rect.left_center() + eg::vec2(x, y), 1.4, M);
                    }
                }
                if drag.on_hover_cursor(eg::CursorIcon::Grab).drag_started() {
                    u.ctx().send_viewport_cmd(Cmd::StartDrag);
                }
            }
            let title = if moving {
                format!("Drag · {} to lock", self.settings.hotkeys.0[1])
            } else if menu {
                "YAVA".to_owned()
            } else {
                format!("{:?} · {} menu", self.mode_kind, self.settings.hotkeys.0[1])
            };
            u.painter().text(
                rect.left_center() + eg::vec2(if menu || moving { 17. } else { 0. }, 0.),
                eg::Align2::LEFT_CENTER,
                title,
                eg::FontId::proportional(16.),
                M,
            );
            u.painter().text(
                rect.right_center(),
                eg::Align2::RIGHT_CENTER,
                &label,
                eg::FontId::monospace(14.),
                if live { C::WHITE } else { GOLD },
            );
            if menu {
                if u.button("Move HUD").clicked() {
                    self.set_overlay(u.ctx(), Overlay::Moving);
                }
                if u.button("×").clicked() {
                    u.ctx().send_viewport_cmd(Cmd::Close);
                }
            }
        });
        u.add_space(4.);
        if !menu {
            if live && self.mode_kind != Mode::Spectator {
                let t = self.game.clock.unwrap_or_default();
                let dead = self.state["hero"]["alive"] == false;
                if self.analysis.fight && !dead {
                    u.colored_label(GOLD, "Fight · critical cues only");
                    return;
                }
                if t < 0 || self.state["map"]["game_state"] == "DOTA_GAMERULES_STATE_HERO_SELECTION"
                {
                    let a = panels::lineup(&self.plan.allies, &self.game.allies);
                    let e = panels::lineup(&self.plan.enemies, &self.game.enemies);
                    let mut picks = draft::rank(&self.pools, &a, &e, &self.game.bans);
                    draft::enrich(&mut picks, &self.pools, &a, &e);
                    u.label(
                        picks
                            .iter()
                            .take(3)
                            .map(|p| p.name)
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                    u.small(draft::gaps(&a).join(" · "));
                    return;
                }
                if dead {
                    for x in self.analysis.review.iter().take(2) {
                        u.small(x);
                    }
                }
                if let Some(r) = self.paths().first() {
                    u.colored_label(
                        M,
                        format!(
                            "{} · {}g · {}",
                            r.items[0],
                            r.gap,
                            r.eta.map(live::time).unwrap_or_default()
                        ),
                    );
                }
                if t >= 1800
                    && let Some(cost) = self.state["hero"]["buyback_cost"]
                        .as_i64()
                        .or_else(|| self.state["player"]["buyback_cost"].as_i64())
                {
                    u.label(format!("Buyback {cost}g"));
                }
                if t >= 1800
                    && let Some(abilities) = self.state["abilities"].as_object()
                {
                    let cds = abilities
                        .values()
                        .filter_map(|x| {
                            let cd = x["cooldown"].as_f64()?;
                            if cd < 30. {
                                return None;
                            }
                            Some(format!(
                                "{} {:.0}s",
                                x["name"].as_str()?.replace('_', " "),
                                cd
                            ))
                        })
                        .take(2)
                        .collect::<Vec<_>>();
                    if !cds.is_empty() {
                        u.small(cds.join(" · "));
                    }
                }
                if self.settings.minimal || dead {
                    u.label(format!(
                        "LH {} · River in {}s",
                        self.state["player"]["last_hits"],
                        120 - t % 120
                    ));
                    return;
                }
                if t < 600 {
                    u.small(&self.analysis.goal);
                }
            }
            if live && self.answer_time.is_some_and(|t| t.elapsed().as_secs() < 30) {
                self.icons
                    .item_line(u, &self.a.chars().take(185).collect::<String>());
            } else if self.selected {
                u.horizontal(|u| {
                    u.strong(name);
                    u.label("→");
                    self.icons.show(u, item, false);
                    u.colored_label(M, item);
                });
            } else if live {
                u.label(self.game.farm(&self.settings));
                if self.mode_kind != Mode::Spectator
                    && self.state["player"]["last_hits"].is_number()
                {
                    let pace = storage::Stats::from(&self.state);
                    u.columns(3, |cols| {
                        for (col, (key, value)) in cols.iter_mut().zip([
                            ("LH", pace.lh),
                            ("GPM", pace.gpm),
                            ("XPM", pace.xpm),
                        ]) {
                            col.horizontal(|u| {
                                u.small(key);
                                u.label(R::new(value.to_string()).strong().size(18.).color(M));
                            });
                        }
                    });
                    if let Some(avg) = self.analysis.baseline.lines().nth(1) {
                        u.small(avg);
                    }
                }
            } else {
                u.label("Waiting for Dota game data");
            }
            return;
        }
        self.strip(u);
        u.add_space(5.);
        u.horizontal(|u| {
            for (i, t) in [
                "Draft", "Items", "Meta", "Coach", "Live", "Settings", "Review",
            ]
            .iter()
            .enumerate()
            {
                if u.add_sized([57., 32.], eg::Button::new(*t).selected(self.tab == i))
                    .clicked()
                {
                    self.tab = i
                }
            }
        });
        u.add_space(10.);
        if !self.err.is_empty() {
            u.colored_label(GOLD, &self.err);
        }
        eg::ScrollArea::vertical()
            .id_salt(self.tab)
            .max_height((u.available_height() - 32.).max(150.))
            .show(u, |u| {
                u.set_min_width(452.);
                match self.tab {
                    5 => {
                        eg::CollapsingHeader::new("Setup & diagnostics")
                            .default_open(!self.settings.setup_done)
                            .show(u, |u| self.diagnostics(u));
                        let before = self.mode_kind;
                        u.horizontal(|u| {
                            for (k, label) in [
                                (Mode::Player, "Player"),
                                (Mode::Practice, "Practice"),
                                (Mode::Spectator, "Spectator / Replay"),
                            ] {
                                u.selectable_value(&mut self.mode_kind, k, label);
                            }
                        });
                        if self.mode_kind != before {
                            self.reset();
                            self.state = V::Null;
                            self.game = Default::default();
                            self.last = None;
                        }
                        let bindings = self.settings.hotkeys;
                        let endpoint = self.settings.base.clone();
                        self.settings.ui(u, &mut self.saved, &mut self.audio);
                        if endpoint != self.settings.base {
                            self.chat.turns.clear();
                            self.chat.last.clear();
                            self.epoch += 1;
                            self.busy = false;
                            self.chat.recording = false;
                            self.stop = None;
                            self.audio.silence();
                        }
                        if bindings != self.settings.hotkeys {
                            if self.key_updates.send(self.settings.hotkeys).is_err() {
                                self.err = "Hotkey listener unavailable".into();
                            }
                            self.saved.clear();
                        }
                    }
                    6 => self.training(u),
                    4 if self.mode_kind == Mode::Spectator => self.spectator(u),
                    4 => self.live_panel(u, live),
                    0 | 1 => self.threats(u, live),
                    2 => self.meta_panel(u),
                    _ => self.coach_panel(u, live),
                }
            });
        u.with_layout(eg::Layout::bottom_up(eg::Align::LEFT), |u| {
            u.label(
                R::new({
                    let [_, menu, hide, quit] = self.settings.hotkeys.0;
                    format!("{menu}  Menu/HUD     {hide}  Hide/show     {quit}  Quit")
                })
                .size(14.)
                .weak(),
            );
        });
    }
}

#[cfg(any(not(windows), test))]
fn paint_notifications(ctx: &eg::Context, alerts: &[String]) {
    eg::CentralPanel::default()
        .frame(eg::Frame::NONE)
        .show(ctx, |u| {
            let painter = u.painter();
            let mut y = u.max_rect().top() + 2.;
            for (i, text) in alerts.iter().enumerate() {
                let color = if i == 0 { GOLD } else { C::WHITE };
                let line = painter.layout(
                    text.clone(),
                    eg::FontId::proportional(20.),
                    color,
                    u.available_width() - 8.,
                );
                let pos = eg::pos2(u.max_rect().center().x - line.size().x / 2., y);
                // Outline the glyphs so bright terrain doesn't wash them out.
                for offset in [
                    eg::vec2(-1., 0.),
                    eg::vec2(1., 0.),
                    eg::vec2(0., -1.),
                    eg::vec2(0., 1.),
                ] {
                    painter.galley_with_override_text_color(pos + offset, line.clone(), C::BLACK);
                }
                y += line.size().y + 6.;
                painter.galley(pos, line, color);
            }
        });
}

#[test]
fn notifications_only_paint_text() {
    let ctx = eg::Context::default();
    let output = ctx.run(Default::default(), |ctx| {
        paint_notifications(ctx, &["Power rune in 5s".into(), "Stack now".into()]);
    });
    let mut text_count = 0;
    for clipped in output.shapes {
        match clipped.shape {
            eg::Shape::Text(_) => text_count += 1,
            eg::Shape::Noop => (),
            eg::Shape::Rect(rect) if rect.fill == C::TRANSPARENT && rect.stroke.is_empty() => (),
            _ => panic!("unexpected notification background"),
        }
    }
    assert!(text_count >= 2);
}
