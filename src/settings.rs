use eframe::egui as eg;
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    pub cache: crate::voice::Cache,
    #[cfg(windows)]
    #[serde(skip)]
    pub default_input: Option<String>,
    pub hotkeys: crate::hotkeys::Bindings,
    pub menu_opacity: u8,
    pub hud_opacity: u8,
    pub base: String,
    #[serde(skip)]
    pub auto: bool,
    pub ptt: bool,
    pub cues: bool,
    pub model: String,
    #[serde(skip)]
    pub vault_notice: String,
    pub setup_done: bool,
    pub minimal: bool,
    pub quiet: i64,
    pub personality: String,
    pub words: u16,
    pub persian: bool,
    #[serde(skip_serializing)]
    pub key: String,
    #[serde(rename = "whisper")]
    pub speech_model: String,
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
            cache: Default::default(),
            #[cfg(windows)]
            default_input: None,
            menu_opacity: 82,
            hud_opacity: 55,
            auto: false,
            ptt: false,
            cues: true,
            base: "http://127.0.0.1:8080/v1".into(),
            model: String::new(),
            vault_notice: String::new(),
            setup_done: false,
            minimal: false,
            quiet: 0,
            personality: "Direct".into(),
            words: 60,
            persian: false,
            key: String::new(),
            speech_model: path().with_file_name("en-ru-uk.tzf").display().to_string(),
            voice: "af_heart".into(),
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
        if s.key.is_empty() {
            s.key = crate::vault::credential(&s.base, None).unwrap_or_default()
        } else {
            let migrated = crate::vault::credential(&s.base, Some(&s.key)).is_ok();
            if !migrated {
                s.vault_notice="Vault unavailable · legacy plaintext key still on disk. Set up the vault before saving. Saving removes the plaintext key.".into()
            } else if let Err(e) = s.save(&path()) {
                s.vault_notice = format!("Could not remove legacy key from settings: {e}")
            }
        }
        if !crate::voice::VOICES.contains(&s.voice.as_str()) {
            s.voice = "af_heart".into();
        }
        if !s.hotkeys.valid() {
            s.hotkeys = Default::default();
        }
        for (k, v) in [("YAVA_MODEL", &mut s.model), ("YAVA_MIC", &mut s.mic)] {
            if let Ok(value) = env::var(k) {
                *v = value
            }
        }
        if !std::path::Path::new(&s.speech_model).is_file()
            && (s.speech_model.is_empty() || s.speech_model.ends_with("en-ru-uk.tzf"))
            && let Ok(exe) = env::current_exe()
            && exe.with_file_name("en-ru-uk.tzf").is_file()
        {
            s.speech_model = exe.with_file_name("en-ru-uk.tzf").display().to_string()
        }
        if s.speech_model.trim().is_empty() {
            s.speech_model = Self::default().speech_model;
        }
        if let Ok(model) = env::var("YAVA_ASR").or_else(|_| env::var("YAVA_WHISPER")) {
            s.speech_model = model;
        }
        if let Ok(base) = env::var("YAVA_BASE")
            && base != s.base
        {
            s.apply_endpoint(base.clone(), crate::vault::credential(&base, None).ok());
        }
        if let Ok(key) = env::var("YAVA_KEY") {
            s.key = key;
        }
        s
    }

    fn apply_endpoint(&mut self, base: String, key: Option<String>) {
        if self.base != base {
            self.key.clear();
            self.base = base;
        }
        if let Some(key) = key {
            self.key = key;
        }
    }

    fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let data = serde_json::to_vec_pretty(self)?;
        fs::create_dir_all(path.parent().unwrap())?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.set_len(0)?;
        file.write_all(&data)
    }
    pub fn persist(&self) -> String {
        let p = path();
        match self.save(&p) {
            Ok(()) => {
                if self.key.is_empty() || env::var("YAVA_KEY").ok().as_ref() == Some(&self.key) {
                    format!("Saved {}", p.display())
                } else {
                    match crate::vault::credential(&self.base, Some(&self.key)) {
                        Ok(_) => "Saved settings and OS credential".into(),
                        Err(e) => format!("Settings saved · key session only · {e}"),
                    }
                }
            }
            Err(e) => e.to_string(),
        }
    }
    pub fn ui(&mut self, u: &mut eg::Ui, msg: &mut String, audio: &mut crate::voice::Runtime) {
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
        u.checkbox(&mut self.minimal, "Minimal HUD");
        u.add(
            eg::Slider::new(&mut self.quiet, 0..=180)
                .text("Mute routine alerts for first N seconds"),
        );
        u.horizontal(|u| {
            u.label("Coach tone");
            u.text_edit_singleline(&mut self.personality);
        });
        u.add(eg::Slider::new(&mut self.words, 15..=120).text("Reply word target"));
        u.checkbox(&mut self.persian, "Persian replies · eSpeak NG voice");
        self.hotkeys.ui(u);
        u.separator();
        u.colored_label(super::M, "OPENAI COMPATIBLE");
        if !self.vault_notice.is_empty() {
            u.colored_label(super::GOLD, &self.vault_notice);
        }
        eg::Grid::new("config").max_col_width(295.).show(u, |u| {
            u.label("Provider");
            let presets = [
                ("Local", "http://127.0.0.1:8080/v1"),
                ("Ollama", "http://127.0.0.1:11434/v1"),
                ("OpenAI", "https://api.openai.com/v1"),
            ];
            let label = presets
                .iter()
                .find(|(_, url)| *url == self.base)
                .map_or("Custom", |p| p.0);
            eg::ComboBox::from_id_salt("provider")
                .selected_text(label)
                .width(260.)
                .show_ui(u, |u| {
                    for (name, url) in presets {
                        if u.selectable_value(&mut self.base, url.into(), name)
                            .changed()
                        {
                            self.auto = false;
                            self.key.clear();
                        }
                    }
                });
            u.end_row();
            u.label("Base URL");
            if u.text_edit_singleline(&mut self.base).changed() {
                self.auto = false;
                self.key.clear()
            }
            u.end_row();
            u.label("Model ID");
            u.text_edit_singleline(&mut self.model);
            u.end_row();
            u.label("Key · OS vault");
            u.add(eg::TextEdit::singleline(&mut self.key).password(true));
            u.end_row();
        });
        u.separator();
        u.horizontal(|u| {
            u.colored_label(super::M, "LOCAL VOICE");
            if u.button("Refresh devices & models").clicked() {
                audio.refresh();
                audio.reload();
            }
        });
        eg::Grid::new("voice").max_col_width(295.).show(u, |u| {
            u.label("Microphone");
            eg::ComboBox::from_id_salt("mic")
                .selected_text(&self.mic)
                .width(260.)
                .truncate()
                .show_ui(u, |u| {
                    u.selectable_value(&mut self.mic, "default".into(), "default");
                    for mic in &audio.devices {
                        u.selectable_value(&mut self.mic, mic.clone(), mic);
                    }
                });
            u.end_row();
            u.label("Speech model");
            let filename = |p: &String| {
                std::path::Path::new(p)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            eg::ComboBox::from_id_salt("asr")
                .selected_text(filename(&self.speech_model))
                .width(260.)
                .truncate()
                .show_ui(u, |u| {
                    for model in &audio.models {
                        u.selectable_value(&mut self.speech_model, model.clone(), filename(model));
                    }
                    if audio.models.is_empty() {
                        u.label("No models found. Use a custom path below.");
                    }
                });
            u.end_row();
            u.label("Kokoro-82M voice");
            eg::ComboBox::from_id_salt("voice_name")
                .selected_text(&self.voice)
                .width(260.)
                .show_ui(u, |u| {
                    for &v in crate::voice::VOICES {
                        u.selectable_value(&mut self.voice, v.into(), v);
                    }
                });
            u.end_row();
        });
        u.collapsing("Custom model path or microphone", |u| {
            u.label("TinyASR .tzf or Whisper .bin");
            u.horizontal(|u| {
                u.text_edit_singleline(&mut audio.custom);
                if u.button("Apply").clicked() {
                    self.speech_model = audio.custom.trim().into();
                    audio.reload();
                }
            });
            u.label("Input device name");
            u.text_edit_singleline(&mut self.mic);
        });
        if !audio.device_status.is_empty() {
            u.label(&audio.device_status);
        }
        if self.speech_model.ends_with(".tzf") {
            u.label(match self.cache.get() {
                Some(Ok(_)) => "TinyASR ready",
                Some(Err(e)) => e,
                None => "Loading TinyASR…",
            });
        }
        if !audio.status.is_empty() {
            u.label(&audio.status);
        }
        if self.speak && u.button("Test voice").clicked() {
            audio.say(
                self,
                if self.persian {
                    "مربی شما آماده است."
                } else {
                    "Your coach is ready."
                },
            );
        }
        u.checkbox(
            &mut self.ptt,
            format!("Enable {} hold-to-talk (20s max)", self.hotkeys.0[0]),
        );
        if self.ptt {
            u.label(
                "Mic stays open. Local commands run on release. Other transcripts go to the coach.",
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
        if u.button("Forget key for this endpoint").clicked() {
            self.key.clear();
            *msg = match crate::vault::credential(&self.base, Some("")) {
                Ok(_) => "Removed from vault".into(),
                Err(e) => format!("Vault: {e}"),
            };
        }
        if u.button("Save settings").clicked() {
            *msg = self.persist();
        }
        u.label(msg.as_str());
    }
}

#[test]
fn secrets_and_auto_coach_stay_out_of_json() {
    let settings = Settings {
        key: "secret-token".into(),
        auto: true,
        ..Default::default()
    };
    let disk = serde_json::to_string(&settings).unwrap();
    assert!(!disk.contains("secret-token"));
    let mut loaded = serde_json::from_str::<Settings>(&disk).unwrap();
    assert!(!loaded.auto);
    loaded.apply_endpoint(settings.base, Some("secret-token".into()));
    assert_eq!(loaded.key, "secret-token");
    loaded.apply_endpoint("https://example.org/v1".into(), None);
    assert!(loaded.key.is_empty());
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
