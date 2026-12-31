use std::{
    io::{self, Read},
    process::Stdio,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
struct Gate {
    sink: Option<(Instant, Sender<Vec<u8>>)>,
    error: Option<String>,
}

impl Gate {
    fn push(&mut self, bytes: &[u8]) {
        if let Some((deadline, tx)) = &self.sink
            && (Instant::now() >= *deadline || tx.send(bytes.to_vec()).is_err())
        {
            self.sink = None;
        }
    }
}

pub struct Input {
    device: String,
    gate: Arc<Mutex<Gate>>,
    shutdown: Sender<()>,
}

pub struct Recording(Arc<Mutex<Gate>>);
impl Drop for Recording {
    fn drop(&mut self) {
        self.0.lock().unwrap().sink = None;
    }
}

impl Input {
    pub fn matches(&self, device: &str) -> bool {
        self.device == device
    }

    pub fn open(device: String) -> Self {
        let gate = Arc::new(Mutex::new(Gate::default()));
        let (shutdown, rx) = mpsc::channel();
        let state = gate.clone();
        let name = device.clone();
        std::thread::spawn(move || {
            let error = pump(&name, &state, rx)
                .err()
                .unwrap_or_else(|| "Stream closed".into());
            let mut gate = state.lock().unwrap();
            gate.error = Some(format!("Microphone {name}: {error}"));
            gate.sink = None;
        });
        Self {
            device,
            gate,
            shutdown,
        }
    }

    pub fn record(&self, seconds: u64) -> (Recording, Samples) {
        let (tx, rx) = mpsc::channel();
        let mut gate = self.gate.lock().unwrap();
        let deadline = Instant::now() + Duration::from_secs(seconds);
        if gate.error.is_none() {
            gate.sink = Some((deadline, tx));
        }
        let samples = Samples {
            rx,
            gate: self.gate.clone(),
            deadline,
            pending: io::Cursor::default(),
        };
        (Recording(self.gate.clone()), samples)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = self.shutdown.send(());
    }
}

fn pump(device: &str, gate: &Mutex<Gate>, shutdown: Receiver<()>) -> Result<(), String> {
    #[cfg(windows)]
    let args = ["-f", "dshow", "-audio_buffer_size", "40"];
    #[cfg(not(windows))]
    let args = ["-f", "pulse", "-fragment_size", "1920"];
    let mut child = crate::background_command("ffmpeg")
        .args(["-nostdin", "-loglevel", "error"])
        .args(args)
        .args([
            "-i",
            device,
            "-ar",
            "16000",
            "-ac",
            "1",
            "-flush_packets",
            "1",
            "-f",
            "s16le",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start ffmpeg: {e}"))?;
    let mut pipe = child.stdout.take().unwrap();
    let mut errors = child.stderr.take().unwrap();
    let stderr = std::thread::spawn(move || {
        let mut message = String::new();
        let _ = errors.read_to_string(&mut message);
        message
    });
    let reader = std::thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut bytes = [0; 3200];
            loop {
                let n = pipe.read(&mut bytes)?;
                if n == 0 {
                    return Ok::<_, io::Error>(());
                }
                gate.lock().unwrap().push(&bytes[..n]);
            }
        });
        while !reader.is_finished() {
            if !matches!(
                shutdown.recv_timeout(Duration::from_millis(50)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        reader.join().unwrap()
    });
    let message = stderr.join().unwrap();
    if !message.trim().is_empty() {
        return Err(message.trim().to_owned());
    }
    reader.map_err(|e| e.to_string())
}

pub struct Samples {
    rx: Receiver<Vec<u8>>,
    gate: Arc<Mutex<Gate>>,
    deadline: Instant,
    pending: io::Cursor<Vec<u8>>,
}
impl Read for Samples {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.pending.read(buf)?;
        if n != 0 || buf.is_empty() {
            return Ok(n);
        }
        match self
            .rx
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
        {
            Ok(bytes) => {
                self.pending = io::Cursor::new(bytes);
                self.pending.read(buf)
            }
            Err(_) => match &self.gate.lock().unwrap().error {
                Some(e) => Err(io::Error::other(e.clone())),
                None => Ok(0),
            },
        }
    }
}

#[test]
fn release_drains_only_the_current_recording() {
    let input = Input {
        device: String::new(),
        gate: Default::default(),
        shutdown: mpsc::channel().0,
    };
    let push = |data: &[u8]| input.gate.lock().unwrap().push(data);
    for phrase in [b"first".as_slice(), b"second"] {
        push(b"idle");
        let (held, mut samples) = input.record(20);
        push(phrase);
        drop(held);
        push(b"idle");
        let mut captured = Vec::new();
        samples.read_to_end(&mut captured).unwrap();
        assert_eq!(captured, phrase);
    }
    let (_held, mut samples) = input.record(0);
    push(b"late");
    assert_eq!(samples.read(&mut [0; 16]).unwrap(), 0);
}
