mod kokoro;
mod runtime;
pub use runtime::*;
use std::{io::Write, process::Stdio};
pub fn record(settings: super::Settings) -> Result<String, String> {
    capture(settings, None)
}
pub fn capture(
    settings: super::Settings,
    stop: Option<std::sync::mpsc::Receiver<()>>,
) -> Result<String, String> {
    let model = std::path::Path::new(settings.speech_model.trim());
    let tiny = model.extension().is_some_and(|ext| ext == "tzf");
    if !model.is_file() {
        return Err(format!(
            "Select a TinyASR .tzf or Whisper .bin file in Settings. Missing {}",
            model.display()
        ));
    }
    if tiny && !model.with_file_name("silero_vad.onnx").is_file() {
        return Err("Place silero_vad.onnx beside the TinyASR model".into());
    }
    #[cfg(windows)]
    let (backend, device) = (
        "dshow",
        windows_input(&settings.mic, settings.default_input)?,
    );
    #[cfg(not(windows))]
    let (backend, device) = ("pulse", settings.mic);
    let mut audio = crate::background_command("ffmpeg")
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
            if tiny { "s16le" } else { "wav" },
            "-",
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start ffmpeg: {e}"))?;
    if let Some(rx) = stop {
        let mut input = audio.stdin.take().unwrap();
        std::thread::spawn(move || {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(20));
            let _ = input.write_all(b"q");
        });
    }
    let audio = audio.wait_with_output().map_err(|e| e.to_string())?;
    if !audio.status.success() {
        return Err(format!(
            "Microphone {device}: {}",
            String::from_utf8_lossy(&audio.stderr).trim()
        ));
    }
    if audio.stdout.is_empty() || audio.stdout.iter().all(|b| *b == 0) {
        return Err("No microphone signal. Check the input device and mute setting.".into());
    }
    if tiny {
        return transcribe(model, &audio.stdout, &settings.cache);
    }
    let mut p = crate::background_command("whisper-cli")
        .arg("-m")
        .arg(model)
        .args(["-nt", "-np", "-f", "-"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start whisper-cli: {e}"))?;
    p.stdin
        .take()
        .unwrap()
        .write_all(&audio.stdout)
        .map_err(|e| e.to_string())?;
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!(
            "Whisper failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn load(model: &std::path::Path) -> Result<tinyasr::Models, String> {
    let read = |file: &std::path::Path| {
        std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))
    };
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &read(model)?,
        vad: &read(&model.with_file_name("silero_vad.onnx"))?,
    })
    .map_err(|e| format!("TinyASR: {e}"))?;
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    Ok(models)
}
fn transcribe(model: &std::path::Path, pcm: &[u8], cache: &Cache) -> Result<String, String> {
    let models = cache
        .get_or_init(|| load(model))
        .as_ref()
        .map_err(Clone::clone)?;
    let samples: Vec<_> = pcm
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.0)
        .collect();
    let mut text = String::new();
    for word in tinyasr::Transcription::new(models, &samples, &[], tinyasr::DEFAULT_BEAM).flatten()
    {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    if text.trim().is_empty() {
        return Err("TinyASR detected no speech. Check the microphone and model language.".into());
    }
    Ok(text)
}

#[cfg(test)]
#[test]
#[ignore = "requires installed English TinyASR model and YAVA_TEST_PCM (16 kHz mono s16le)"]
fn english_recording() {
    let pcm = std::fs::read(std::env::var("YAVA_TEST_PCM").unwrap()).unwrap();
    let text = transcribe(
        std::path::Path::new(&super::Settings::load().speech_model),
        &pcm,
        &Cache::default(),
    )
    .unwrap();
    println!("{text}");
    assert!(!text.is_empty());
}

#[cfg(windows)]
fn windows_input(setting: &str, default: Option<String>) -> Result<String, String> {
    let name = setting.trim();
    if !name.is_empty() && !name.eq_ignore_ascii_case("default") {
        return Ok(format!("audio={name}"));
    }
    let first = match default {
        Some(name) => name,
        None => devices()?.remove(0),
    };
    Ok(format!("audio={first}"))
}

fn devices() -> Result<Vec<String>, String> {
    let mut cmd = crate::background_command("ffmpeg");
    #[cfg(windows)]
    cmd.args([
        "-hide_banner",
        "-list_devices",
        "true",
        "-f",
        "dshow",
        "-i",
        "dummy",
    ]);
    #[cfg(not(windows))]
    cmd.args(["-hide_banner", "-sources", "pulse"]);
    let output = cmd
        .output()
        .map_err(|e| format!("Cannot start ffmpeg: {e}"))?;
    let list = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let names: Vec<_> = list
        .lines()
        .filter_map(|line| input_name(line, cfg!(windows)))
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        Err("No microphones found. Check FFmpeg and microphone permissions.".into())
    } else {
        Ok(names)
    }
}

fn input_name(line: &str, windows: bool) -> Option<&str> {
    if windows {
        let (_, quoted) = line.trim_end().strip_suffix(" (audio)")?.split_once('"')?;
        quoted.strip_suffix('"').filter(|name| !name.is_empty())
    } else {
        let (name, _) = line.split_once(" [")?;
        let name = name.trim().trim_start_matches('*').trim();
        (!name.is_empty() && !name.ends_with(".monitor")).then_some(name)
    }
}

#[test]
fn microphone_names() {
    assert_eq!(
        input_name(r#"[dshow @ 00] "Mic (USB – 2)" (audio)"#, true),
        Some("Mic (USB – 2)")
    );
    assert_eq!(input_name(r#"[dshow @ 00] "Webcam" (video)"#, true), None);
    assert_eq!(
        input_name("* RDPSource [RDP Source] (none)", false),
        Some("RDPSource")
    );
    assert_eq!(input_name("  Sink.monitor [Monitor]", false), None);
}
