mod ai;
mod app;
mod engine;
mod gsi;
mod notifications;
mod platform;
mod providers;
mod settings;
mod storage;
mod ui;
mod voice;
use draft::RULES;
use engine::{builds, draft, live};
use gsi::status;
use platform::hotkeys;
use settings::Settings;
use ui::panels;
use voice as speech;

use ai::Msg;
use eframe::egui::{self as eg, Color32 as C, RichText as R, ViewportCommand as Cmd};
use serde_json::Value as V;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};
const M: C = C::from_rgb(89, 230, 190);
const GOLD: C = C::from_rgb(255, 191, 110);
use engine::analysis::{Analysis, Mode};
struct App {
    replay: bool,
    recorder: Option<std::fs::File>,
    draft_key: String,
    last_draft: String,

    icons: ui::icons::Icons,
    analysis: Analysis,
    db: Option<rusqlite::Connection>,
    mode_kind: Mode,
    stop: Option<Sender<()>>,
    send_voice: bool,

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
        let replay = std::env::var_os("YAVA_REPLAY");
        if let Some(path) = replay.clone() {
            thread::spawn(move || {
                if let Err(e) = std::fs::File::open(path)
                    .map_err(|e| e.to_string())
                    .and_then(|f| gsi::replay::play(f, s.clone()))
                {
                    let _ = s.send(Msg::Error(e));
                }
            });
        } else {
            thread::spawn(move || gsi::listen(s));
        }
        let recorder =
            std::env::var_os("YAVA_RECORD").and_then(|p| match std::fs::File::create_new(p) {
                Ok(f) => Some(f),
                Err(e) => {
                    let _ = tx.send(Msg::Error(format!("Capture: {e}")));
                    None
                }
            });
        let s = tx.clone();
        thread::spawn(move || {
            if let Err(e) = hotkeys::keys(&s) {
                let _ = s.send(Msg::Error(e.to_string()));
            }
        });
        let s = tx.clone();
        thread::spawn(move || hotkeys::ptt(s));
        let shot = std::env::var("YAVA_SCREENSHOT").ok();
        Self {
            icons: Default::default(),
            analysis: Default::default(),
            db: storage::open().ok(),
            replay: replay.is_some(),
            recorder,
            draft_key: String::new(),
            last_draft: String::new(),
            mode_kind: if replay.is_some() {
                Mode::Practice
            } else {
                Mode::Player
            },
            stop: None,
            send_voice: false,
            tx,
            rx,
            state: V::Null,
            last: None,
            err: String::new(),
            mode: 0,
            tab: if shot.as_deref() == Some("review") {
                6
            } else if shot.as_deref() == Some("live") {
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
    fn reset(&mut self) {
        self.plan = panels::Plan {
            follow: true,
            ..Default::default()
        };
        self.draft_key.clear();
        self.last_draft.clear();
        self.epoch += 1;
        self.next_tip = 0;
        self.analysis = Default::default();
        self.settings.auto = false;
        self.answer_time = None;
        self.selected = false;
        self.q.clear();
        self.a.clear();
        self.stop = None;
        self.send_voice = false;
    }
    fn refresh(&mut self) {
        self.patch = "Loading…".into();
        spawn(self.tx.clone(), || Msg::Meta(ai::meta()))
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &eg::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, c: &eg::Context, _: &mut eframe::Frame) {
        c.request_repaint_after(Duration::from_millis(80));
        self.process(c);
        if self.mode == 2 {
            return;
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
                .with_inner_size([496., 672.])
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
    assert_eq!(builds::owned(&v), vec!["blink"]);
}
#[test]
fn pub_rates() {
    assert_eq!(
        stats(&serde_json::json!({"pub_pick":20000,"pub_win":11000})),
        (55., 20000)
    );
    assert_eq!(stats(&V::Null), (0., 0));
}
