mod builds;
mod draft;
mod gsi;
mod hotkeys;
mod live;
mod panels;
mod settings;
mod speech;
use draft::RULES;
use gsi::{inventory, status};
use settings::Settings;
mod io;
use eframe::egui::{self as eg, Color32 as C, RichText as R, ViewportCommand as Cmd};
use io::Msg;
use serde_json::Value as V;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};
const M: C = C::from_rgb(89, 230, 190);
const GOLD: C = C::from_rgb(255, 191, 110);
struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    state: V,
    last: Option<Instant>,
    err: String,
    mode: u32,
    tab: usize,
    rule: usize,
    heroes: Vec<V>,
    patch: String,
    filter: String,
    q: String,
    a: String,
    busy: bool,
    epoch: u64,
    next_tip: i64,
    answer_time: Option<Instant>,
    settings: Settings,
    game: live::Live,
    plan: panels::Plan,
    saved: String,
    selected: bool,
    shot: Option<String>,
}
fn spawn(tx: Sender<Msg>, f: impl FnOnce() -> Msg + Send + 'static) {
    thread::spawn(move || {
        let _ = tx.send(f());
    });
}
fn stats(h: &V) -> (f64, u64) {
    let n = h["pub_pick"].as_u64().unwrap_or_default();
    (
        100. * h["pub_win"].as_f64().unwrap_or_default() / n.max(1) as f64,
        n,
    )
}
impl App {
    fn new() -> Self {
        let (tx, rx) = channel();
        let s = tx.clone();
        thread::spawn(move || gsi::listen(s));
        let s = tx.clone();
        thread::spawn(move || {
            if let Err(e) = hotkeys::keys(&s) {
                let _ = s.send(Msg::Error(e.to_string()));
            }
        });
        let shot = std::env::var("YAVA_SCREENSHOT").ok();
        Self {
            tx,
            rx,
            state: V::Null,
            last: None,
            err: String::new(),
            mode: 0,
            tab: if shot.as_deref() == Some("live") {
                4
            } else if shot.as_deref() == Some("items") {
                1
            } else if shot.as_deref() == Some("settings") {
                5
            } else if shot.as_deref() == Some("meta") {
                2
            } else {
                0
            },
            rule: 0,
            heroes: vec![],
            patch: "".into(),
            filter: String::new(),
            q: String::new(),
            a: String::new(),
            busy: false,
            epoch: 0,
            next_tip: 0,
            answer_time: None,
            settings: Settings::load(),
            game: live::Live::default(),
            plan: panels::Plan {
                follow: true,
                ..Default::default()
            },
            saved: String::new(),
            selected: false,
            shot,
        }
    }
    fn refresh(&mut self) {
        self.patch = "Loading…".into();
        spawn(self.tx.clone(), || Msg::Meta(io::meta()))
    }
    fn draw(&mut self, u: &mut eg::Ui) {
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
            u.label(R::new("   /   DOTA 2").weak());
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
        let alerts = if live {
            self.game.alerts(&self.settings)
        } else {
            vec![]
        };
        if !alerts.is_empty() {
            eg::Frame::new()
                .fill(C::from_rgb(66, 48, 30))
                .inner_margin(5)
                .show(u, |u| {
                    u.colored_label(GOLD, alerts.join("   •   "));
                });
        }
        if self.mode == 1 {
            if live && self.answer_time.is_some_and(|t| t.elapsed().as_secs() < 30) {
                u.label(self.a.chars().take(185).collect::<String>());
            } else if self.selected {
                u.label(format!("{name}    /    {item}      •      F8 menu"));
            } else if live {
                u.label(self.game.farm(&self.settings));
            } else {
                u.label("F8   Open coach");
            }
            return;
        }
        u.add_space(9.);
        u.horizontal(|u| {
            for (i, t) in ["Draft", "Items", "Meta", "Coach", "Live", "Settings"]
                .iter()
                .enumerate()
            {
                if u.add_sized([69., 32.], eg::Button::new(*t).selected(self.tab == i))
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
                    4 => self.live_panel(u, live),
                    5 => self.settings.ui(u, &mut self.saved),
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
impl eframe::App for App {
    fn clear_color(&self, _: &eg::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, c: &eg::Context, _: &mut eframe::Frame) {
        c.request_repaint_after(Duration::from_millis(80));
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
                Msg::State(v) => {
                    if self.game.update(&v) {
                        self.plan = panels::Plan {
                            follow: true,
                            ..Default::default()
                        };
                        self.epoch += 1;
                        self.next_tip = 0;
                        self.settings.auto = false;
                        self.answer_time = None;
                        self.selected = false;
                        self.a.clear();
                        self.q.clear()
                    }
                    if self.plan.follow {
                        let n = builds::hero(v["hero"]["name"].as_str().unwrap_or(""));
                        if !n.is_empty() && n != self.plan.hero {
                            self.plan.hero = n.into();
                            self.plan.items.clear();
                            self.plan.loaded = 0
                        }
                    }
                    self.state = v;
                    self.last = Some(Instant::now())
                }
                Msg::Error(e) => self.err = e,
                Msg::Key(k) => {
                    if k == 2 {
                        c.send_viewport_cmd(Cmd::Close);
                        continue;
                    }
                    self.mode = if k == 0 {
                        u32::from(self.mode == 0)
                    } else if self.mode == 2 {
                        0
                    } else {
                        2
                    };
                    c.send_viewport_cmd(Cmd::MousePassthrough(self.mode != 0));
                    c.send_viewport_cmd(Cmd::InnerSize(eg::vec2(
                        496.,
                        if self.mode == 0 { 558. } else { 196. },
                    )));
                    if self.mode == 0 {
                        c.send_viewport_cmd(Cmd::Focus)
                    }
                }
                Msg::Meta(Ok((v, p))) => {
                    self.patch = p;
                    self.heroes = v.as_array().cloned().unwrap_or_default();
                    self.heroes.retain(|h| stats(h).1 >= 10000);
                    self.heroes
                        .sort_by(|a, b| stats(b).0.total_cmp(&stats(a).0))
                }
                Msg::Meta(Err(e)) => self.patch = e,
                Msg::Answer(epoch, a) => {
                    self.busy = false;
                    if epoch != self.epoch {
                        continue;
                    }
                    if a.is_err() {
                        self.settings.auto = false
                    }
                    self.answer_time = Some(Instant::now());
                    self.a = a.unwrap_or_else(|e| e)
                }
                Msg::Speech(r) => {
                    self.busy = false;
                    self.a = match r {
                        Ok(t) => {
                            self.q = t;
                            "Review before sending".into()
                        }
                        Err(e) => e,
                    }
                }
            }
        }
        if self.mode == 2 {
            return;
        }
        if self.settings.auto
            && !self.busy
            && self.last.is_some_and(|t| t.elapsed().as_secs() < 15)
            && self.state["map"]["paused"] != true
            && self.state["map"]["game_state"] == "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
            && let Some(t) = self.game.clock.filter(|t| *t >= self.next_tip)
        {
            self.next_tip = t + 120;
            self.busy = true;
            let (cfg, context, epoch) = (self.settings.clone(), self.context(true), self.epoch);
            spawn(self.tx.clone(), move || {
                Msg::Answer(
                    epoch,
                    io::ask(
                        context,
                        "Give one actionable next move in under 25 words.".into(),
                        cfg,
                    ),
                )
            });
        }
        if self.tab == 2 && self.patch.is_empty() {
            self.refresh()
        }
        eg::CentralPanel::default()
            .frame(
                eg::Frame::new()
                    .inner_margin(20)
                    .corner_radius(17)
                    .fill(C::from_rgba_unmultiplied(13, 23, 36, 243))
                    .stroke(eg::Stroke::new(1., C::from_rgb(52, 86, 96))),
            )
            .show(c, |u| self.draw(u));
        if let Some(path) = &self.shot
            && c.input(|i| i.time) > 2.
            && (self.tab != 2 || !self.heroes.is_empty())
        {
            c.send_viewport_cmd(Cmd::Screenshot(Default::default()));
            let events = c.input(|i| i.events.clone());
            {
                for e in &events {
                    if let eg::Event::Screenshot { image, .. } = e {
                        let bytes: Vec<_> = image
                            .pixels
                            .iter()
                            .flat_map(|p| p.to_srgba_unmultiplied())
                            .collect();
                        image::save_buffer(
                            format!("docs/{path}.png"),
                            &bytes,
                            image.width() as _,
                            image.height() as _,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                        c.send_viewport_cmd(Cmd::Close);
                    }
                }
            }
        }
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Yava",
        eframe::NativeOptions {
            viewport: eg::ViewportBuilder::default()
                .with_inner_size([496., 558.])
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_position([40., 80.]),
            ..Default::default()
        },
        Box::new(|cc| {
            let mut v = eg::Visuals::dark();
            v.selection.bg_fill = C::from_rgb(23, 103, 95);
            v.widgets.inactive.weak_bg_fill = C::from_rgb(33, 47, 64);
            v.override_text_color = Some(C::from_rgb(223, 234, 242));
            cc.egui_ctx.set_visuals(v);
            cc.egui_ctx
                .all_styles_mut(|s| s.text_styles.values_mut().for_each(|f| f.size += 2.));
            Ok(Box::new(App::new()))
        }),
    )
}

#[test]
fn gsi_snapshot() {
    let v = serde_json::json!({"map":{"clock_time":-9},"hero":{"name":"npc_dota_hero_axe"},"items":{"slot0":{"name":"item_blink"},"slot1":{"name":"empty"}}});
    assert_eq!(status(&v), "AXE   -0:09");
    assert_eq!(inventory(&v), "blink");
}
#[test]
fn pub_rates() {
    assert_eq!(
        stats(&serde_json::json!({"pub_pick":20000,"pub_win":11000})),
        (55., 20000)
    );
    assert_eq!(stats(&V::Null), (0., 0));
}
