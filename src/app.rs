use crate::*;
impl App {
    pub fn process(&mut self, c: &eg::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Build(id, result) => {
                    if id == self.plan.loaded {
                        match result {
                            Ok(lines) => {
                                self.plan.items = lines;
                                self.plan.note = "OpenDota · purchase counts by phase".into()
                            }
                            Err(e) => self.plan.note = e,
                        }
                    }
                }
                Msg::Matchups(result) => {
                    self.pools.note = match result {
                        Ok(data) => {
                            self.pools.stats.extend(data);
                            "Loaded · historical, mixed patches".into()
                        }
                        Err(e) => e,
                    }
                }
                Msg::State(v) => {
                    if gsi::spectator(&v) != (self.mode_kind == Mode::Spectator) {
                        continue;
                    }
                    if self.mode_kind != Mode::Spectator
                        && let Some(f) = &mut self.recorder
                        && let Err(e) = gsi::replay::record(f, &v)
                    {
                        self.recorder = None;
                        self.err = e.to_string()
                    }
                    if self.game.update(&v) {
                        self.reset()
                    }
                    if self.mode_kind == Mode::Spectator {
                        gsi::draft(&v, &mut self.game)
                    } else {
                        let db = if self.mode_kind == Mode::Player
                            && !self.replay
                            && self.shot.is_none()
                        {
                            self.db.as_ref()
                        } else {
                            None
                        };
                        if let Some(db) = db
                            && !self.game.match_id.is_empty()
                        {
                            if self.draft_key != self.game.match_id {
                                self.draft_key = self.game.match_id.clone();
                                storage::restore_draft(
                                    db,
                                    &self.draft_key,
                                    &mut self.game,
                                    &mut self.plan,
                                );
                            }
                            let lineup = format!(
                                "{:?}|{:?}|{}|{}",
                                self.game.allies,
                                self.game.enemies,
                                self.plan.allies,
                                self.plan.enemies
                            );
                            if self.last_draft != lineup {
                                if let Err(e) =
                                    storage::save_draft(db, &self.draft_key, &self.game, &self.plan)
                                {
                                    self.err = e.to_string()
                                }
                                self.last_draft = lineup;
                            }
                        }
                        self.analysis
                            .observe(&v, &mut self.game, &self.settings, db);
                        if std::mem::take(&mut self.analysis.refresh_history)
                            && let Some(db) = db
                            && let Err(e) = mastery::history(db, &mut self.pools)
                        {
                            self.err = e.to_string()
                        }
                    }
                    if self.plan.follow {
                        let n = builds::hero(v["hero"]["name"].as_str().unwrap_or(""));
                        if !n.is_empty() && n != self.plan.hero {
                            self.plan.hero = n.into();
                            self.plan.items.clear();
                            self.plan.loaded = 0;
                            if let Some(id) =
                                builds::HEROES[v["hero"]["name"].as_str().unwrap_or("")][0].as_u64()
                            {
                                self.plan.loaded = id;
                                self.plan.note = "Loading OpenDota…".into();
                                spawn(self.tx.clone(), move || Msg::Build(id, builds::popular(id)))
                            }
                        }
                    }
                    self.state = v;
                    if self.mode_kind != Mode::Spectator
                        && let Some(t) = self.game.clock
                        && self.state["player"]["gold"].is_number()
                        && !self.plan.items.is_empty()
                        && self.plan.follow
                        && let Some(route) = self.paths().first()
                        && route.gap == 0
                        && t > 120
                        && self.analysis.affordable != route.items[0]
                    {
                        self.analysis.affordable = route.items[0].clone();
                        self.analysis.notes.push(
                            t,
                            1,
                            "afford",
                            format!("{} in budget · check buyback", route.items[0]),
                        );
                    }
                    self.last = Some(Instant::now())
                }
                Msg::Error(e) => self.err = e,
                Msg::Key(k) => {
                    if k == 2 {
                        c.send_viewport_cmd(Cmd::Close);
                        continue;
                    }
                    self.set_overlay(c, self.mode.toggle(k == 0));
                }
                Msg::Meta(Ok((v, p))) => {
                    self.patch = p;
                    self.heroes = v.as_array().cloned().unwrap_or_default();
                    self.heroes.retain(|h| stats(h).1 >= 10000);
                    self.heroes
                        .sort_by(|a, b| stats(b).0.total_cmp(&stats(a).0))
                }
                Msg::Meta(Err(e)) => self.patch = e,
                Msg::Transcript(epoch, text) => {
                    if epoch == self.epoch {
                        self.a = format!("Listening… {text}");
                        self.answer_time = Some(Instant::now());
                    }
                }
                Msg::Reply(epoch, text) => {
                    if epoch == self.epoch {
                        self.a = text;
                        self.answer_time = Some(Instant::now());
                    }
                }
                Msg::Sentence(epoch, text) => {
                    if epoch == self.epoch && self.settings.speak && !self.settings.persian {
                        self.audio.say(&self.settings, &text);
                    }
                }
                Msg::Answer(epoch, a) => {
                    if epoch != self.epoch {
                        continue;
                    }
                    self.busy = false;
                    self.chat.latency = self.chat.started.take().map(|t| t.elapsed());
                    if let Ok(reply) = &a {
                        self.chat.last = reply.clone();
                        self.chat
                            .turns
                            .push_front((std::mem::take(&mut self.chat.pending), reply.clone()));
                        self.chat.turns.truncate(4);
                        if self.settings.speak && self.settings.persian {
                            self.audio.say(&self.settings, reply)
                        }
                    }

                    if a.is_err() {
                        self.settings.auto = false
                    }
                    self.answer_time = Some(Instant::now());
                    self.a = a.unwrap_or_else(|e| e)
                }
                Msg::Talk(down) => {
                    if !down {
                        self.stop = None;
                    } else if self.settings.ptt
                        && !self.chat.recording
                        && self.mode != Overlay::Hidden
                    {
                        self.audio.silence();
                        self.epoch += 1;
                        self.chat.recording = true;
                        self.chat.started = Some(Instant::now());
                        self.busy = true;
                        self.send_voice = true;
                        self.stop = self.audio.start(
                            self.tx.clone(),
                            self.epoch,
                            self.settings.clone(),
                            true,
                        );
                    }
                }
                Msg::Speech(epoch, r) => {
                    if epoch != self.epoch {
                        continue;
                    }
                    self.stop = None;
                    self.chat.recording = false;
                    self.voice_duration = self.chat.started.take().map(|t| t.elapsed());
                    let send = std::mem::take(&mut self.send_voice);

                    self.busy = false;
                    self.a = match r {
                        Ok(t) => {
                            self.q = t;
                            if send && self.mode != Overlay::Hidden && !self.q.trim().is_empty() {
                                if let Some(answer) = self.command(c) {
                                    self.a = answer;
                                    continue;
                                }
                                let (q, ctx) = (
                                    self.q.clone(),
                                    self.context(
                                        self.last.is_some_and(|t| t.elapsed().as_secs() < 15),
                                    ),
                                );
                                self.busy = true;
                                self.ask(ctx, q);
                                "Thinking…".into()
                            } else {
                                if self.tab != 5 {
                                    self.tab = 3;
                                }
                                self.answer_time = Some(Instant::now());
                                format!("{} · {} to review", self.q, self.settings.hotkeys.0[1])
                            }
                        }
                        Err(e) => {
                            self.answer_time = Some(Instant::now());
                            if self.tab != 5 {
                                self.tab = 3;
                            }
                            e
                        }
                    }
                }
            }
        }
        if self.mode == Overlay::Hidden {
            return;
        }
        if self.settings.auto
            && !self.busy
            && self.last.is_some_and(|t| t.elapsed().as_secs() < 15)
            && self.state["map"]["paused"] != true
            && self.state["map"]["game_state"] == "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
            && self.mode_kind != Mode::Spectator
            && let Some(t) = self.game.clock.filter(|t| {
                *t >= self.next_tip || (self.analysis.trigger.is_some() && *t >= self.next_tip - 90)
            })
        {
            self.next_tip = t + 120;
            let prompt = format!(
                "{} in under 25 words.",
                self.analysis
                    .trigger
                    .take()
                    .as_deref()
                    .unwrap_or("Give one actionable next move")
            );
            self.busy = true;
            self.ask(self.context(true), prompt);
        }
        if self.tab == 2 && self.patch.is_empty() {
            self.refresh()
        }
    }
}
