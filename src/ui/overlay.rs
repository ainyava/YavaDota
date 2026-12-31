use crate::*;
impl App {
    pub fn draw(&mut self, u: &mut eg::Ui) {
        let live = self.last.is_some_and(|t| t.elapsed().as_secs() < 15);
        let label = if live {
            status(&self.state)
        } else {
            "GSI   /   WAITING".into()
        };
        let (name, _, _, item, _) = RULES[self.rule];
        u.horizontal(|u| {
            if u.label(R::new("YAVA").strong().size(23.).color(M))
                .interact(eg::Sense::drag())
                .drag_started()
            {
                u.ctx().send_viewport_cmd(Cmd::StartDrag)
            }
            u.label(R::new(format!("{:?}", self.mode_kind)).weak());
            u.with_layout(eg::Layout::right_to_left(eg::Align::Center), |u| {
                if self.mode == 0 && u.button("×").clicked() {
                    u.ctx().send_viewport_cmd(Cmd::Close)
                }
                u.label(
                    R::new(&label)
                        .monospace()
                        .color(if live { M } else { GOLD }),
                );
            });
        });
        let mut alerts = if live {
            self.game.alerts(&self.settings)
        } else {
            vec![]
        };
        if self.settings.cues
            && live
            && let Some(text) = self
                .analysis
                .notes
                .current(self.game.clock.unwrap_or(0), self.analysis.fight)
        {
            alerts.insert(0, text.to_owned())
        }
        if self.analysis.fight {
            alerts.truncate(1)
        }
        if self.stop.is_some() {
            alerts.insert(0, "Listening · release F7".into())
        }
        if !alerts.is_empty() {
            eg::Frame::new()
                .fill(C::from_rgb(66, 48, 30))
                .inner_margin(5)
                .show(u, |u| {
                    self.icons.item_line(u, &alerts.join("   •   "));
                });
        }
        if self.mode == 1 {
            if live && self.answer_time.is_some_and(|t| t.elapsed().as_secs() < 30) {
                self.icons
                    .item_line(u, &self.a.chars().take(185).collect::<String>());
            } else if self.selected {
                self.icons.show(u, item, false);
                u.label(format!("{name}    /    {item}      •      F8 menu"));
            } else if live {
                u.label(self.game.farm(&self.settings));
                if self.mode_kind != Mode::Spectator
                    && self.state["player"]["last_hits"].is_number()
                {
                    let pace = storage::Stats::from(&self.state);
                    u.colored_label(
                        M,
                        format!("LH {}  ·  GPM {}  ·  XPM {}", pace.lh, pace.gpm, pace.xpm),
                    );
                    if let Some(avg) = self.analysis.baseline.lines().nth(1) {
                        u.small(avg);
                    }
                }
            } else {
                u.label("F8   Open coach");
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
                        self.settings.ui(u, &mut self.saved)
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
                R::new("F8  Menu / HUD      F9  Hide / show      F10  Quit")
                    .monospace()
                    .weak(),
            );
        });
    }
}
