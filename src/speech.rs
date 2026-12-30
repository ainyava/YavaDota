use std::{
    io::Write,
    process::{Command, Stdio},
};
pub fn record(settings: super::Settings) -> Result<String, String> {
    let model = settings.whisper;
    #[cfg(windows)]
    let (backend, device) = ("dshow", format!("audio={}", settings.mic));
    #[cfg(not(windows))]
    let (backend, device) = ("pulse", settings.mic);
    let audio = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            backend,
            "-i",
            &device,
            "-t",
            "5",
            "-ar",
            "16000",
            "-ac",
            "1",
            "-f",
            "wav",
            "-",
        ])
        .output()
        .map_err(|e| e.to_string())?;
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
