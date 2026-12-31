mod input;
mod kokoro;
mod runtime;
pub use input::Recording;
pub use runtime::*;
use std::{
    io::{Read, Write},
    process::Stdio,
};

fn device(cfg: &crate::Settings) -> Result<String, String> {
    #[cfg(windows)]
    {
        windows_input(&cfg.mic, cfg.default_input.clone())
    }
    #[cfg(not(windows))]
    {
        Ok(cfg.mic.clone())
    }
}

impl Runtime {
    pub fn start(
        &mut self,
        tx: std::sync::mpsc::Sender<crate::Msg>,
        epoch: u64,
        settings: crate::Settings,
        ptt: bool,
    ) -> Option<Recording> {
        let mut temporary = None;
        let input = match &self.input {
            Some(input) => input,
            None => {
                let name = match device(&settings) {
                    Ok(name) => name,
                    Err(e) => {
                        let _ = tx.send(crate::Msg::Speech(epoch, Err(e)));
                        return None;
                    }
                };
                temporary.insert(input::Input::open(name))
            }
        };
        let seconds = if ptt { 20 } else { 5 };
        let (guard, samples) = input.record(seconds);
        let (held, timed) = if ptt {
            (Some(guard), None)
        } else {
            (None, Some(guard))
        };

        crate::spawn(tx.clone(), move || {
            let _keep_alive = (temporary, timed);
            crate::Msg::Speech(
                epoch,
                capture(settings, samples.take(seconds * 32000), |text| {
                    let _ = tx.send(crate::Msg::Transcript(epoch, text));
                }),
            )
        });
        held
    }
}
fn capture(
    settings: super::Settings,
    mut pcm: impl Read,
    update: impl FnMut(String),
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

    if tiny {
        return transcribe(model, pcm, &settings.cache, update);
    }
    let mut raw = Vec::new();
    pcm.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if raw.iter().all(|b| *b == 0) {
        return Err("No microphone signal. Check the input device and mute setting.".into());
    }
    let mut wav = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut wav,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .map_err(|e| e.to_string())?;
    for pair in raw.chunks_exact(2) {
        writer
            .write_sample(i16::from_le_bytes([pair[0], pair[1]]))
            .map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    let mut p = crate::background_command("whisper-cli")
        .arg("-m")
        .arg(model)
        .args(["-l", if settings.persian { "auto" } else { "en" }])
        .args(["-nt", "-np", "-f", "-"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start whisper-cli: {e}"))?;
    p.stdin
        .take()
        .unwrap()
        .write_all(wav.get_ref())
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
fn append(text: &mut String, words: Vec<tinyasr::Word>) {
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

fn transcribe(
    model: &std::path::Path,
    mut pcm: impl std::io::Read,
    cache: &Cache,
    mut update: impl FnMut(String),
) -> Result<String, String> {
    let models = cache
        .get_or_init(|| load(model))
        .as_ref()
        .map_err(Clone::clone)?;
    let start = std::time::Instant::now();
    let mut session = tinyasr::Session::new(
        models,
        &[],
        tinyasr::Options {
            clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
            ..Default::default()
        },
    );
    let mut text = String::new();
    let mut buf = [0; 3200];
    let mut carry = 0;
    let mut signal = false;
    loop {
        let n = pcm.read(&mut buf[carry..]).map_err(|e| e.to_string())?;
        let events = if n == 0 {
            session.finish()
        } else {
            let len = n + carry;
            let samples: Vec<_> = buf[..len]
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.)
                .collect();
            signal |= samples.iter().any(|&v| v != 0.);
            carry = len % 2;
            if carry != 0 {
                buf[0] = buf[len - 1];
            }
            session.push(&samples)
        };
        let mut preview = None;
        for event in events {
            use tinyasr::Event::*;
            match event {
                Commit(words) => {
                    append(&mut text, words);
                    preview = Some(text.clone());
                }
                Replace(words) => {
                    text.clear();
                    append(&mut text, words);
                    preview = Some(text.clone());
                }
                Partial { open, tail } => {
                    let mut live = text.clone();
                    append(&mut live, open);
                    append(&mut live, tail);
                    preview = Some(live);
                }
                _ => {}
            }
        }
        if n == 0 {
            break;
        }
        if let Some(live) = preview {
            update(live);
        }
    }
    if !signal {
        return Err("No microphone signal. Check the input device and mute setting.".into());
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
        &pcm[..],
        &Cache::default(),
        |s| println!("{s}"),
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
        None => return Err("No default microphone available. Refresh devices & models.".into()),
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
