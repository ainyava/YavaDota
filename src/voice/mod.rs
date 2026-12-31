use std::{
    io::Write,
    process::{Command, Stdio},
};
pub fn record(settings: super::Settings) -> Result<String, String> {
    capture(settings, None)
}
pub fn capture(
    settings: super::Settings,
    stop: Option<std::sync::mpsc::Receiver<()>>,
) -> Result<String, String> {
    let model = settings.whisper;
    if model.trim().is_empty() {
        return Err("Select a Whisper model in Settings".into());
    }
    #[cfg(windows)]
    let (backend, device) = ("dshow", format!("audio={}", settings.mic));
    #[cfg(not(windows))]
    let (backend, device) = ("pulse", settings.mic);
    let mut audio = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            backend,
            "-i",
            &device,
            "-t",
            if stop.is_some() { "20" } else { "5" },
            "-ar",
            "16000",
            "-ac",
            "1",
            "-f",
            "wav",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(rx) = stop {
        let mut input = audio.stdin.take().unwrap();
        std::thread::spawn(move || {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(20));
            let _ = input.write_all(b"q");
        });
    }
    let audio = audio.wait_with_output().map_err(|e| e.to_string())?;
    if !audio.status.success() {
        return Err("Microphone failed".into());
    }
    let mut p = Command::new("whisper-cli")
        .args(["-m", &model, "-nt", "-np", "-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    p.stdin
        .take()
        .unwrap()
        .write_all(&audio.stdout)
        .map_err(|e| e.to_string())?;
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err("Transcription failed".into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}
