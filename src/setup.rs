use crate::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub fn libraries() -> Vec<PathBuf> {
    let mut roots = vec![];
    for key in ["ProgramFiles(x86)", "ProgramFiles", "HOME"] {
        if let Some(dir) = std::env::var_os(key) {
            for sub in [
                "Steam",
                ".steam/steam",
                ".local/share/Steam",
                ".var/app/com.valvesoftware.Steam/data/Steam",
            ] {
                roots.push(PathBuf::from(&dir).join(sub));
            }
        }
    }
    for root in roots.clone() {
        if let Ok(vdf) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            for line in vdf.lines() {
                let parts: Vec<_> = line.split('"').collect();
                if parts.get(1) == Some(&"path")
                    && let Some(path) = parts.get(3)
                {
                    roots.push(path.replace("\\\\", "\\").into())
                }
            }
        }
    }
    let mut cfg: Vec<_> = roots
        .into_iter()
        .filter_map(|root| {
            root.join("steamapps/common/dota 2 beta/game/dota/cfg")
                .canonicalize()
                .ok()
        })
        .collect();
    cfg.sort();
    cfg.dedup();
    cfg
}
fn install(dir: &Path) -> std::io::Result<()> {
    let path = dir.join("gamestate_integration");
    fs::create_dir_all(&path)?;
    let file = path.join("gamestate_integration_yava.cfg");
    let config = include_bytes!("../gamestate_integration_yava.cfg");
    if let Ok(data) = fs::read(&file) {
        if data == config {
            return Ok(());
        }
        fs::File::create_new(file.with_extension("cfg.bak"))?.write_all(&data)?;
    }
    fs::write(file, config)
}
impl App {
    pub fn diagnostics(&mut self, u: &mut eg::Ui) {
        u.strong("1 · Connect Dota");
        if self.dirs.is_empty() {
            u.label("No Steam library detected. See README for manual installation.");
        }
        for path in &self.dirs {
            u.small(path.display().to_string());
            if u.button("Install GSI · back up existing config").clicked() {
                self.saved = install(path)
                    .map(|_| "Installed · restart Dota".into())
                    .unwrap_or_else(|e| e.to_string());
            }
        }
        u.label("Set -gamestateintegration in Steam launch options and start a match.");
        u.label(&self.saved);
        u.label(format!(
            "Last GSI update · {}",
            self.last
                .map(|t| format!("{} ms ago", t.elapsed().as_millis()))
                .unwrap_or("waiting".into())
        ));
        if let Some(sent) = self.state["provider"]["timestamp"].as_f64()
            && let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            && let Some(last) = self.last
        {
            let lag = (now.as_secs_f64() - last.elapsed().as_secs_f64() - sent).max(0.);
            u.small(format!(
                "Provider to display ~{lag:.1}s · depends on clock precision"
            ));
        }
        let missing = ["map", "hero", "player", "items", "abilities", "events"]
            .into_iter()
            .filter(|k| self.state[*k].is_null())
            .collect::<Vec<_>>();
        u.small(format!("Missing sections · {}", missing.join(", ")));
        u.strong("2 · Check voice");
        u.label(format!(
            "{} microphones · ASR model {} · {}",
            self.audio.devices.len(),
            if Path::new(&self.settings.speech_model).is_file() {
                "found"
            } else {
                "missing"
            },
            self.audio.status
        ));
        if u.add_enabled(
            !self.busy,
            eg::Button::new("Test microphone & transcription locally (5s)"),
        )
        .clicked()
        {
            self.busy = true;
            self.chat.recording = true;
            self.send_voice = false;
            self.chat.started = Some(Instant::now());
            self.audio.silence();
            self.audio
                .start(self.tx.clone(), self.epoch, self.settings.clone(), false);
        }
        u.strong("3 · Configure provider below");
        if u.add_enabled(
            !self.busy,
            eg::Button::new("Test coach · send a short test prompt"),
        )
        .clicked()
        {
            self.ask("{}".into(), "Reply with OK".into())
        }
        let duration = |d: Option<Duration>| {
            d.map(|t| format!("{} ms", t.as_millis()))
                .unwrap_or("—".into())
        };
        u.label(format!(
            "Coach {} · Voice with capture {}",
            duration(self.chat.latency),
            duration(self.voice_duration)
        ));
        if !ui::persian::show(u, &self.a) {
            u.label(&self.a);
        }
        if !self.settings.setup_done && u.button("Finish setup & save settings").clicked() {
            self.settings.setup_done = true;
            self.saved = self.settings.persist();
        }
    }
}
