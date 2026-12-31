use crate::{Settings, settings};
use std::{
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver},
    },
    thread,
};

pub type Cache = Arc<OnceLock<Result<tinyasr::Models, String>>>;
pub const VOICES: &[&str] = &[
    "af_heart",
    "af_alloy",
    "af_aoede",
    "af_bella",
    "af_jessica",
    "af_kore",
    "af_nicole",
    "af_nova",
    "af_river",
    "af_sarah",
    "af_sky",
    "am_adam",
    "am_echo",
    "am_eric",
    "am_fenrir",
    "am_liam",
    "am_michael",
    "am_onyx",
    "am_puck",
    "am_santa",
    "bf_alice",
    "bf_emma",
    "bf_isabella",
    "bf_lily",
    "bm_daniel",
    "bm_fable",
    "bm_george",
    "bm_lewis",
];

#[derive(Default)]
pub struct Runtime {
    persian: Option<std::process::Child>,
    pub(super) input: Option<super::input::Input>,
    pub models: Vec<String>,
    pub devices: Vec<String>,
    discovery: Option<Receiver<Result<Vec<String>, String>>>,
    pub device_status: String,
    pub custom: String,
    path: String,
    enabled: bool,
    worker: Option<super::kokoro::Worker>,
    pub status: String,
}

impl Runtime {
    pub fn say(&mut self, cfg: &Settings, text: &str) {
        if cfg.persian && text.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) {
            self.silence();
            match crate::background_command("espeak-ng")
                .args(["-v", "fa", "--", text])
                .spawn()
            {
                Ok(child) => self.persian = Some(child),
                Err(e) => self.status = format!("eSpeak NG: {e}"),
            }
        } else {
            self.speak(&cfg.voice, text)
        }
    }
    pub fn silence(&mut self) {
        if let Some(mut child) = self.persian.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(worker) = &mut self.worker {
            worker.clear();
        }
    }
    pub fn reload(&mut self) {
        if self.status.starts_with("Kokoro:") {
            self.worker = None;
        }
        self.input = None;
        self.path.clear();
    }
    pub fn refresh(&mut self) {
        self.models = settings::path()
            .parent()
            .unwrap()
            .read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| {
                matches!(p.extension().and_then(|e| e.to_str()), Some("tzf" | "bin"))
                    && !p
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("voices-")
            })
            .map(|p| p.display().to_string())
            .collect();
        self.models.sort();
        let (tx, rx) = mpsc::channel();
        self.discovery = Some(rx);
        self.device_status = "Scanning microphones…".into();
        thread::spawn(move || {
            let _ = tx.send(super::devices());
        });
    }

    pub fn sync(&mut self, cfg: &mut Settings) {
        if let Some(result) = self.discovery.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.discovery = None;
            self.device_status = match result {
                Ok(list) => {
                    self.devices = list;
                    String::new()
                }
                Err(e) => {
                    self.devices.clear();
                    e
                }
            };
        }
        #[cfg(windows)]
        {
            cfg.default_input = self.devices.first().cloned();
        }
        if !cfg.ptt {
            self.input = None;
        } else if let Ok(name) = super::device(cfg)
            && !self
                .input
                .as_ref()
                .is_some_and(|input| input.matches(&name))
        {
            self.input = Some(super::input::Input::open(name));
        }
        if self.path != cfg.speech_model {
            self.path = cfg.speech_model.clone();
            self.custom = self.path.clone();
            cfg.cache = Default::default();
            if self.path.trim().ends_with(".tzf") {
                let path = self.path.clone();
                let cache = cfg.cache.clone();
                thread::spawn(move || {
                    cache.get_or_init(|| super::load(path.trim().as_ref()));
                });
            }
        }
        if self.enabled && !cfg.speak {
            self.silence();
        }
        self.enabled = cfg.speak;
        if self.worker.is_none() {
            self.worker = Some(super::kokoro::Worker::start(cfg.voice.clone()));
            self.status = "Loading Kokoro-82M…".into();
        }
        if let Some(worker) = &self.worker {
            for result in worker.messages.try_iter() {
                self.status = match result {
                    Ok(()) => "Kokoro-82M ready".into(),
                    Err(e) => format!("Kokoro: {e}"),
                };
            }
        }
    }

    pub fn speak(&mut self, voice: &str, text: &str) {
        if let Some(worker) = &self.worker
            && !worker.speak(voice, text)
        {
            self.status = "Kokoro: Check model files and refresh devices & models.".into();
        }
    }
}
#[test]
fn cache_follows_model_only() {
    let mut cfg = Settings {
        speech_model: "a.tzf".into(),
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime.sync(&mut cfg);
    let initial = cfg.cache.clone();
    cfg.mic = "USB".into();
    runtime.sync(&mut cfg);
    assert!(Arc::ptr_eq(&initial, &cfg.cache));
    cfg.speech_model = "b.tzf".into();
    runtime.sync(&mut cfg);
    assert!(!Arc::ptr_eq(&initial, &cfg.cache));
}

#[test]
#[ignore = "requires native ONNX Runtime, Kokoro files and audio output"]
fn kokoro_reuses_session() {
    let worker = super::kokoro::Worker::start("af_heart".into());
    let wait = || {
        worker
            .messages
            .recv_timeout(std::time::Duration::from_secs(60))
            .unwrap()
            .unwrap()
    };
    wait();
    for voice in ["af_heart", "bm_george"] {
        assert!(worker.speak(voice, "Your coach is ready."));
        wait();
    }
}
