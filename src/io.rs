use serde_json::{Value as V, json};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    sync::mpsc::Sender,
};
#[cfg(not(windows))]
use x11rb::{connection::Connection, protocol::xproto::*};
pub enum Msg {
    State(V),
    Key(u32),
    Error(String),
    Meta(Result<(V, String), String>),
    Answer(Result<String, String>),
    Speech(Result<String, String>),
}
pub fn listen(tx: Sender<Msg>) {
    let server = match tiny_http::Server::http("127.0.0.1:38765") {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(Msg::Error(e.to_string()));
            return;
        }
    };
    for mut r in server.incoming_requests() {
        let code = if r.method() == &tiny_http::Method::Post
            && r.body_length().is_some_and(|n| n <= 262144)
            && let Ok(v) = serde_json::from_reader::<_, V>(r.as_reader())
            && v["map"].is_object()
        {
            let _ = tx.send(Msg::State(v));
            200
        } else {
            400
        };
        let _ = r.respond(tiny_http::Response::empty(code));
    }
}
#[cfg(not(windows))]
pub fn keys(tx: &Sender<Msg>) -> Result<(), Box<dyn std::error::Error>> {
    let (c, i) = x11rb::connect(None)?;
    let s = c.setup();
    let m = c
        .get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1)?
        .reply()?;
    let mut codes = vec![];
    for (n, row) in m.keysyms.chunks(m.keysyms_per_keycode as usize).enumerate() {
        if (0xffc5..=0xffc7).contains(&row[0]) {
            let k = s.min_keycode + n as u8;
            for mask in [0u16, 2, 16, 18] {
                c.grab_key(
                    false,
                    s.roots[i].root,
                    mask.into(),
                    k,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )?
                .check()?;
            }
            codes.push((k, row[0] - 0xffc5));
        }
    }
    loop {
        if let x11rb::protocol::Event::KeyPress(e) = c.wait_for_event()?
            && let Some((_, key)) = codes.iter().find(|x| x.0 == e.detail)
        {
            tx.send(Msg::Key(*key))?;
        }
    }
}
fn run(c: &mut Command) -> Result<String, String> {
    let out = c
        .output()
        .map_err(|e| format!("{:?} {e}", c.get_program()))?;
    if !out.status.success() {
        return Err(format!("{:?} failed ({})", c.get_program(), out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
pub fn meta() -> Result<(V, String), String> {
    let get = |url: &str| -> Result<V, String> {
        serde_json::from_str(&run(Command::new("curl").args(["-fsS", "-m", "12", url]))?)
            .map_err(|e| e.to_string())
    };
    let heroes = get("https://api.opendota.com/api/heroStats")?;
    let patch = get("https://www.dota2.com/datafeed/patchnoteslist")
        .ok()
        .and_then(|v| {
            Some(
                v["patches"].as_array()?.last()?["patch_name"]
                    .as_str()?
                    .to_owned(),
            )
        })
        .unwrap_or("unknown".into());
    Ok((heroes, patch))
}
pub fn ask(context: String, q: String, speak: bool) -> Result<String, String> {
    let base = env::var("YAVA_BASE").map_err(|_| "Set YAVA_BASE and YAVA_MODEL")?;
    let model = env::var("YAVA_MODEL").map_err(|_| "Set YAVA_MODEL")?;
    let body = json!({"model":model,"messages":[{"role":"system","content":"Coach Dota 2 in 60 words. Give a choice, timing and tradeoff. Never assume hidden information or invent patch changes."},{"role":"user","content":format!("{context}\n{q}")}]});
    let mut c = Command::new("curl");
    c.args([
        "-sS",
        "-m",
        "60",
        "-H",
        "Content-Type: application/json",
        "--config",
        "-",
        "--url",
        &format!("{}/chat/completions", base.trim_end_matches('/')),
    ]);
    let mut config = format!("data-binary = {}\n", json!(body.to_string()));
    if let Ok(key) = env::var("YAVA_KEY") {
        if key.chars().any(char::is_control) {
            return Err("Invalid API key".into());
        }
        config.push_str(&format!(
            "header = {}\n",
            json!(format!("Authorization: Bearer {key}"))
        ));
    }
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(config.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let v: V = serde_json::from_slice(&out.stdout).map_err(|_| "Check API URL and connection")?;
    let a = v["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| format!("API error {}", v["error"]["message"]))?
        .to_owned();
    if speak
        && Command::new("espeak-ng")
            .arg("--stdin")
            .stdin(Stdio::piped())
            .spawn()
            .and_then(|mut p| {
                p.stdin.take().unwrap().write_all(a.as_bytes())?;
                p.wait()
            })
            .is_err()
    {
        return Ok(format!("{a}\nSpeech unavailable"));
    }
    Ok(a)
}
pub fn record() -> Result<String, String> {
    let model = env::var("YAVA_WHISPER").map_err(|_| "Set YAVA_WHISPER to a whisper.cpp model")?;
    #[cfg(windows)]
    let (backend, device) = (
        "dshow",
        format!(
            "audio={}",
            env::var("YAVA_MIC").map_err(|_| "Set YAVA_MIC to your DirectShow microphone name")?
        ),
    );
    #[cfg(not(windows))]
    let (backend, device) = ("pulse", String::from("default"));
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

#[cfg(windows)]
pub fn keys(tx: &Sender<Msg>) -> Result<(), Box<dyn std::error::Error>> {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, VK_F8},
        WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
    };
    let hwnd = std::ptr::null_mut();
    // Thread-owned registrations are released when this worker exits.
    for id in 0..3 {
        if unsafe { RegisterHotKey(hwnd, id, MOD_NOREPEAT, VK_F8 as u32 + id as u32) } == 0 {
            return Err(format!(
                "F{} unavailable: {}",
                8 + id,
                std::io::Error::last_os_error()
            )
            .into());
        }
    }
    // MSG is plain Win32 data. GetMessageW writes it on this thread.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        match unsafe { GetMessageW(&mut msg, hwnd, 0, 0) } {
            -1 => return Err(std::io::Error::last_os_error().into()),
            0 => return Ok(()),
            _ if msg.message == WM_HOTKEY => tx.send(Msg::Key(msg.wParam as u32))?,
            _ => {}
        }
    }
}
