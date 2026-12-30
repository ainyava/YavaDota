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
const RULES: [(&str, &str, &str, &str, &str); 8] = [
    (
        "Illusions",
        "Phantom Lancer, Naga Siren, Terrorblade",
        "Earthshaker / Axe",
        "Mjollnir",
        "Cast Static Charge on the frontliner before the swarm commits. Avoid single-target bursts until the real hero is identified.",
    ),
    (
        "Healing",
        "Huskar, Alchemist, Morphling",
        "Ancient Apparition / Axe",
        "Spirit Vessel",
        "Apply on the focus target after a dispel. A ranged core can consider Eye of Skadi instead.",
    ),
    (
        "Evasion",
        "Phantom Assassin, Windranger",
        "Lina / Lion",
        "Monkey King Bar",
        "Buy on a right-click core when misses cost kills. Early magic damage can delay this purchase.",
    ),
    (
        "Invisibility",
        "Riki, Bounty Hunter, Clinkz",
        "Slardar / Zeus",
        "Dust of Appearance",
        "Carry detection before leaving lane. Place sentries around objectives and fight inside their coverage.",
    ),
    (
        "Magic burst",
        "Lina, Zeus, Leshrac",
        "Anti-Mage / Pugna",
        "Pipe of Insight",
        "Coordinate one team barrier before the first volley. Consider BKB on a core that needs uninterrupted attacks.",
    ),
    (
        "Mobile cores",
        "Storm Spirit, Puck, Ember Spirit",
        "Disruptor / Silencer",
        "Orchid Malevolence",
        "Aim for a timing before defensive dispels. Chain silence with allied control instead of stacking both.",
    ),
    (
        "Physical dive",
        "Ursa, Sven, Lifestealer",
        "Winter Wyvern / Vengeful Spirit",
        "Force Staff",
        "Keep distance from the first jump and push an ally to safety. Ghost Scepter can protect a support.",
    ),
    (
        "Passives",
        "Bristleback, Spectre, Timbersaw",
        "Viper / Hoodwink",
        "Silver Edge",
        "Check whether the relevant passive can be broken. Coordinate damage during the break window.",
    ),
];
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
    speak: bool,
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
fn status(v: &V) -> String {
    let t = v["map"]["clock_time"].as_i64().unwrap_or_default();
    let hero = v["hero"]["name"]
        .as_str()
        .unwrap_or("Draft")
        .trim_start_matches("npc_dota_hero_")
        .replace('_', " ");
    format!(
        "{}   {}{}:{:02}",
        hero.to_uppercase(),
        if t < 0 { "-" } else { "" },
        t.abs() / 60,
        t.abs() % 60
    )
}
impl App {
    fn new() -> Self {
        let (tx, rx) = channel();
        let s = tx.clone();
        thread::spawn(move || io::listen(s));
        let s = tx.clone();
        thread::spawn(move || {
            if let Err(e) = io::keys(&s) {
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
            tab: if shot.as_deref() == Some("meta") {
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
            speak: false,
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
        let (name, examples, picks, item, tip) = RULES[self.rule];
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
        if self.mode == 1 {
            u.label(format!("{name}    /    {item}      •      F8 menu"));
            return;
        }
        u.add_space(9.);
        u.horizontal(|u| {
            for (i, t) in ["Draft", "Items", "Meta", "Coach"].iter().enumerate() {
                if u.add_sized([108., 32.], eg::Button::new(*t).selected(self.tab == i))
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
        eg::ScrollArea::vertical().max_height(380.).show(u, |u| {
            u.set_min_width(452.);
            match self.tab {
                0 | 1 => {
                    u.label(R::new("ENEMY THREAT    /    SELECT ONE").monospace().color(M));
                    u.add_space(5.);
                    eg::Grid::new("choices").spacing([8., 6.]).show(u, |u| {
                        for (i, r) in RULES.iter().enumerate() {
                            if u.add_sized([221., 28.], eg::Button::new(r.0).selected(i == self.rule)).clicked() {
                                self.rule = i;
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
                    u.label(R::new(main).size(23.).strong());
                    u.colored_label(GOLD, other);
                    u.label(tip);
                    if self.tab == 1 && live {
                        u.label(inventory(&self.state));
                    }
                }
                2 => {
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
                        if !format!("{n} {}", h["roles"]).to_lowercase().contains(&self.filter.to_lowercase()) {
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
                _ => {
                    u.colored_label(M, format!("MATCH QUESTION    /    {name}"));
                    u.label("Send shares your text, active hero, clock, inventory and selected threat with your configured provider.");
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
                                self.a = "Listening…".into();
                                spawn(self.tx.clone(), || Msg::Speech(io::record()))
                            }
                            if u.add_enabled(!self.q.trim().is_empty(), eg::Button::new("Send")).clicked() {
                                let context = format!(
                                    "Threat: {name}. {}",
                                    if live {
                                        format!("{label} {}", inventory(&self.state))
                                    } else {
                                        "No live game".into()
                                    }
                                );
                                let (q, s) = (self.q.clone(), self.speak);
                                self.busy = true;
                                self.a = "Thinking…".into();
                                spawn(self.tx.clone(), move || Msg::Answer(io::ask(context, q, s)))
                            }
                            u.checkbox(&mut self.speak, "Speak answer");
                        });
                    });
                    u.separator();
                    u.label(&self.a);
                }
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
fn inventory(v: &V) -> String {
    v["items"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|x| x["name"].as_str())
        .filter(|x| *x != "empty")
        .map(|x| x.trim_start_matches("item_"))
        .collect::<Vec<_>>()
        .join(", ")
}
impl eframe::App for App {
    fn clear_color(&self, _: &eg::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, c: &eg::Context, _: &mut eframe::Frame) {
        c.request_repaint_after(Duration::from_millis(80));
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::State(v) => {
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
                        if self.mode == 0 { 558. } else { 96. },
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
                Msg::Answer(a) => {
                    self.busy = false;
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
            && c.input(|i| i.time) > 1.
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
