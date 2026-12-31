use loqui_g2p::{Dialect, G2p, OovFallback};
use ort::{session::Session, value::Tensor};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn asset(name: &str) -> Result<PathBuf> {
    let beside = std::env::current_exe()?.with_file_name(name);
    let config = crate::settings::path().with_file_name(name);
    if beside.is_file() {
        Ok(beside)
    } else if config.is_file() {
        Ok(config)
    } else {
        Err(format!("Missing {name}. Place it beside Yava.").into())
    }
}

struct Engine {
    session: Session,
    vocab: HashMap<char, i64>,
    voices: zip::ZipArchive<File>,
    dialects: [Option<G2p>; 2],
    style: Vec<f32>,
    current: String,
}

impl Engine {
    fn new() -> Result<Self> {
        let model = asset("kokoro-v1.0.int8.onnx")?;
        let voices = zip::ZipArchive::new(File::open(asset("voices-v1.0.bin")?)?)?;
        let library = asset(if cfg!(windows) {
            "onnxruntime.dll"
        } else {
            "libonnxruntime.so"
        })?;
        ort::init_from(library)?.commit();
        let session = Session::builder()?
            .with_intra_threads(2)?
            .commit_from_file(model)?;
        Ok(Self {
            session,
            voices,
            vocab: serde_json::from_str(include_str!("vocab.json"))?,
            dialects: [None, None],
            style: Vec::new(),
            current: String::new(),
        })
    }

    fn select(&mut self, voice: &str) -> Result<&G2p> {
        let dialect = Dialect::for_kokoro_voice(voice).ok_or("Unsupported voice")?;
        let g2p = &mut self.dialects[usize::from(dialect == Dialect::British)];
        if g2p.is_none() {
            *g2p = Some(G2p::new(dialect, OovFallback::Neural)?);
        }
        if self.current != voice {
            // The v1.0 pack is an NPZ archive of little-endian [510,1,256] f32 arrays.
            let mut file = self.voices.by_name(&format!("{voice}.npy"))?;
            let mut header = [0; 10];
            file.read_exact(&mut header)?;
            let len = u16::from_le_bytes([header[8], header[9]]) as usize;
            if &header[..8] != b"\x93NUMPY\x01\x00"
                || file.size() != (10 + len + 510 * 256 * 4) as u64
            {
                return Err("Invalid Kokoro voice file".into());
            }
            let mut metadata = vec![0; len];
            file.read_exact(&mut metadata)?;
            let metadata = std::str::from_utf8(&metadata)?;
            if !metadata.contains("'<f4'") || !metadata.contains("(510, 1, 256)") {
                return Err("Unsupported voice format".into());
            }
            let mut bytes = vec![0; 510 * 256 * 4];
            file.read_exact(&mut bytes)?;
            self.style = bytes
                .chunks_exact(4)
                .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
                .collect();
            self.current = voice.into();
        }
        Ok(g2p.as_ref().unwrap())
    }

    fn speak(
        &mut self,
        voice: &str,
        text: &str,
        cancel: &Arc<AtomicBool>,
        playback: &SyncSender<(Arc<AtomicBool>, Vec<f32>)>,
    ) -> Result<()> {
        let phonemes = self.select(voice)?.phonemize(text);
        let tokens: Vec<i64> = phonemes
            .chars()
            .filter_map(|c| self.vocab.get(&c).copied())
            .collect();
        if tokens.is_empty() {
            return Err("No pronounceable text".into());
        }
        let mut rest = tokens.as_slice();
        while !rest.is_empty() && !cancel.load(Ordering::Relaxed) {
            let n = chunk_len(rest);
            let mut ids = Vec::with_capacity(n + 2);
            ids.push(0);
            ids.extend_from_slice(&rest[..n]);
            ids.push(0);
            let input = Tensor::from_array(([1, ids.len()], ids))?;
            let style =
                Tensor::from_array(([1, 256], self.style[(n - 1) * 256..n * 256].to_vec()))?;
            let speed = Tensor::from_array(([1], vec![1f32]))?;
            let output = self
                .session
                .run(ort::inputs!["tokens"=>input,"style"=>style,"speed"=>speed])?;
            let (_, audio) = output[0].try_extract_tensor::<f32>()?;
            if !audio.iter().any(|x| x.abs() > 0.0001) {
                return Err("Kokoro generated silent audio".into());
            }
            if !cancel.load(Ordering::Relaxed) {
                playback.send((cancel.clone(), audio.to_vec()))?;
            }
            rest = &rest[n..];
        }
        Ok(())
    }
}

// Kokoro punctuation IDs 1–8 and space 16. Prefer a sentence boundary.
fn chunk_len(tokens: &[i64]) -> usize {
    if tokens.len() <= 160 {
        return tokens.len();
    }
    let prefix = &tokens[..160];
    prefix
        .iter()
        .rposition(|id| matches!(id, 1..=8))
        .filter(|&i| i >= 40)
        .or_else(|| prefix.iter().rposition(|&id| id == 16))
        .map_or(160, |i| i + 1)
}

#[cfg(windows)]
fn play(samples: &[f32], _cancel: &AtomicBool) -> Result<()> {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT};
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut wav = hound::WavWriter::new(
        &mut buffer,
        hound::WavSpec {
            channels: 1,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for &s in samples {
        wav.write_sample((s * 32767.) as i16)?;
    }
    wav.finalize()?;
    // Synchronous SND_MEMORY keeps the WAV alive until WinMM finishes reading it.
    if unsafe {
        PlaySoundW(
            buffer.get_ref().as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_NODEFAULT,
        )
    } == 0
    {
        return Err("Windows audio playback failed".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn play(samples: &[f32], _cancel: &AtomicBool) -> Result<()> {
    use std::{io::Write, process::Stdio};
    let mut player = crate::background_command("ffplay")
        .args([
            "-nodisp",
            "-autoexit",
            "-loglevel",
            "error",
            "-f",
            "f32le",
            "-ar",
            "24000",
            "-i",
            "-",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let bytes: Vec<_> = samples.iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut stdin = player.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    while player.try_wait()?.is_none() {
        if _cancel.load(Ordering::Relaxed) {
            let _ = player.kill();
            let _ = player.wait();
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let status = player.wait()?;
    writer.join().map_err(|_| "ffplay writer failed")??;
    if !status.success() {
        return Err("ffplay failed".into());
    }
    Ok(())
}

pub struct Worker {
    requests: Sender<(String, String, Arc<AtomicBool>)>,
    cancel: Arc<AtomicBool>,
    pub messages: Receiver<std::result::Result<(), String>>,
}

impl Worker {
    pub fn start(initial: String) -> Self {
        let (requests, rx) = mpsc::channel::<(String, String, Arc<AtomicBool>)>();
        let (tx, messages) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (playback, clips) = mpsc::sync_channel::<(Arc<AtomicBool>, Vec<f32>)>(1);
        let status = tx.clone();
        std::thread::spawn(move || {
            for (stop, samples) in clips {
                if !stop.load(Ordering::Relaxed) {
                    let _ = status.send(play(&samples, &stop).map_err(|e| e.to_string()));
                }
            }
        });
        std::thread::spawn(move || {
            let run = || -> Result<()> {
                let mut engine = Engine::new()?;
                engine.select(&initial)?;
                tx.send(Ok(()))?;
                for (voice, text, stop) in rx {
                    if !stop.load(Ordering::Relaxed)
                        && let Err(e) = engine.speak(&voice, &text, &stop, &playback)
                    {
                        tx.send(Err(e.to_string()))?;
                    }
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = tx.send(Err(e.to_string()));
            }
        });
        Self {
            requests,
            cancel,
            messages,
        }
    }
    pub fn clear(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::Audio::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
        self.cancel = Arc::new(AtomicBool::new(false));
    }

    pub fn speak(&self, voice: &str, text: &str) -> bool {
        self.requests
            .send((voice.into(), text.into(), self.cancel.clone()))
            .is_ok()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::Audio::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
    }
}

#[test]
fn chunks_prefer_sentence_then_word_boundaries() {
    let mut ids = vec![24; 600];
    assert_eq!(chunk_len(&ids), 160);
    ids[140] = 16;
    assert_eq!(chunk_len(&ids), 141);
    ids[55] = 4;
    assert_eq!(chunk_len(&ids), 56);
    assert_eq!(chunk_len(&ids[..130]), 130);
}
