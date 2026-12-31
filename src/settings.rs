use eframe::egui as eg;
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkeys: crate::hotkeys::Bindings,
    pub menu_opacity: u8,
    pub hud_opacity: u8,
    pub base: String,
    #[serde(skip)]
    pub auto: bool,
    pub ptt: bool,
    pub voice_send: bool,
    pub cues: bool,
    pub model: String,
    #[serde(skip)]
    pub key: String,
    pub whisper: String,
    pub mic: String,
    pub voice: String,
    pub speak: bool,
    pub runes: bool,
    pub stack: bool,
    pub danger: bool,
    pub rosh: bool,
    pub lead: i64,
    pub pull: i64,
    pub role: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkeys: Default::default(),
            menu_opacity: 82,
            hud_opacity: 55,
            auto: false,
            ptt: false,
            voice_send: false,
            cues: true,
            base: "http://127.0.0.1:8080/v1".into(),
            model: String::new(),
            key: String::new(),
            whisper: String::new(),
            voice: "en".into(),
            mic: "default".into(),
            speak: false,
            runes: true,
            stack: true,
            danger: true,
            rosh: true,
            lead: 10,
            pull: 53,
            role: "Core".into(),
        }
    }
}
pub fn path() -> PathBuf {
    let dir = env::var_os("APPDATA")
        .or_else(|| env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    dir.join("yava-dota/settings.json")
}
impl Settings {
    pub fn load() -> Self {
        let mut s: Self = fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !s.hotkeys.valid() {
            s.hotkeys = Default::default();
        }
        for (k, v) in [
            ("YAVA_BASE", &mut s.base),
            ("YAVA_MODEL", &mut s.model),
            ("YAVA_MIC", &mut s.mic),
            ("YAVA_WHISPER", &mut s.whisper),
        ] {
            if let Ok(value) = env::var(k) {
                *v = value
            }
        }
        if env::var("YAVA_BASE").is_ok() {
            s.key = env::var("YAVA_KEY").unwrap_or_default()
        }
        s
    }
    pub fn ui(&mut self, u: &mut eg::Ui, msg: &mut String) {
        u.colored_label(super::M, "BACKGROUND OPACITY");
        u.add(
            eg::Slider::new(&mut self.menu_opacity, 30..=100)
                .suffix("%")
                .text("Menu"),
        );
        u.add(
            eg::Slider::new(&mut self.hud_opacity, 0..=100)
                .suffix("%")
                .text("HUD"),
        );
        u.separator();
        self.hotkeys.ui(u);
        u.separator();
        u.colored_label(super::M, "OPENAI COMPATIBLE");
        u.horizontal(|u| {
            for (label, url) in [
                ("Local", "http://127.0.0.1:8080/v1"),
                ("Ollama", "http://127.0.0.1:11434/v1"),
                ("OpenAI", "https://api.openai.com/v1"),
            ] {
                if u.button(label).clicked() {
                    self.base = url.into();
                    self.auto = false;
                    self.key.clear()
                }
            }
        });
        eg::Grid::new("config").max_col_width(295.).show(u, |u| {
            u.label("Base URL");
            if u.text_edit_singleline(&mut self.base).changed() {
                self.auto = false;
                self.key.clear()
            }
            u.end_row();
            u.label("Model ID");
            u.text_edit_singleline(&mut self.model);
            u.end_row();
            u.label("Key · session only");
            u.add(eg::TextEdit::singleline(&mut self.key).password(true));
            u.end_row();
            for (label, v) in [
                ("Whisper model file", &mut self.whisper),
                ("Microphone", &mut self.mic),
                ("eSpeak voice", &mut self.voice),
            ] {
                u.label(label);
                u.text_edit_singleline(v);
                u.end_row()
            }
        });
        u.checkbox(
            &mut self.ptt,
            format!("Enable {} hold-to-talk (20s max)", self.hotkeys.0[0]),
        );
        if self.ptt {
            u.checkbox(
                &mut self.voice_send,
                "Send voice transcript with context on release",
            );
        }
        u.checkbox(&mut self.cues, "Show event notifications");
        u.checkbox(&mut self.speak, "Speak replies locally");
        u.separator();
        u.colored_label(super::M, "HUD REMINDERS");
        u.horizontal_wrapped(|u| {
            u.checkbox(&mut self.runes, "Runes");
            u.checkbox(&mut self.stack, "Stacks");
            u.checkbox(&mut self.rosh, "Roshan");
            u.checkbox(&mut self.danger, "Map risk");
        });
        u.add(eg::Slider::new(&mut self.lead, 3..=25).text("Rune lead (s)"));
        u.add(eg::Slider::new(&mut self.pull, 50..=56).text("Camp pull second"));
        if u.button("Save settings").clicked() {
            let p = path();
            *msg = match fs::create_dir_all(p.parent().unwrap())
                .and_then(|_| fs::write(&p, serde_json::to_vec_pretty(self)?))
            {
                Ok(()) => format!("Saved {}", p.display()),
                Err(e) => e.to_string(),
            };
        }
        u.label(msg.as_str());
    }
}

#[test]
fn secrets_are_session_only() {
    let settings = Settings {
        key: "secret-token".into(),
        auto: true,
        ..Default::default()
    };
    let disk = serde_json::to_string(&settings).unwrap();
    assert!(!disk.contains("secret-token"));
    assert!(!serde_json::from_str::<Settings>(&disk).unwrap().auto);
}

#[test]
fn opacity_defaults_and_save() {
    let mut settings: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!((settings.menu_opacity, settings.hud_opacity), (82, 55));
    settings.menu_opacity = 95;
    settings.hud_opacity = 0;
    let saved: Settings = serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
    assert_eq!((saved.menu_opacity, saved.hud_opacity), (95, 0));
}
