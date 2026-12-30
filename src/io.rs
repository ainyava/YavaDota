use serde_json::{Value as V, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
pub enum Msg {
    State(V),
    Build(u64, Result<Vec<String>, String>),
    Key(u32),
    Error(String),
    Meta(Result<(V, String), String>),
    Answer(u64, Result<String, String>),
    Speech(Result<String, String>),
}
pub fn run(c: &mut Command) -> Result<String, String> {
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
pub fn ask(context: String, q: String, settings: super::Settings) -> Result<String, String> {
    let base = settings.base;
    let model = settings.model;
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err("Use an HTTP(S) endpoint".into());
    }
    if model.trim().is_empty() {
        return Err("Choose a model in Settings".into());
    }
    let body = json!({"model":model,"messages":[{"role":"system","content":"Coach Dota 2 in 60 words. Give a choice, timing and tradeoff. Never assume hidden information or invent patch changes."},{"role":"user","content":format!("{context}\n{q}")}]});
    let mut c = Command::new("curl");
    c.args([
        "-q",
        "--globoff",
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
    let key = settings.key;
    if !key.is_empty() {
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
    if settings.speak
        && Command::new("espeak-ng")
            .args(["-v", &settings.voice, "--stdin"])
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

#[test]
fn provider_receives_context() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let cfg = crate::Settings {
        base: format!("http://{}/v1", server.server_addr()),
        model: "local-test".into(),
        key: "test-key".into(),
        ..Default::default()
    };
    let mock = std::thread::spawn(move || {
        let mut req = server
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(req.url(), "/v1/chat/completions");
        assert!(
            req.headers()
                .iter()
                .any(|h| h.field.equiv("Authorization") && h.value.as_str() == "Bearer test-key")
        );
        let body: V = serde_json::from_reader(req.as_reader()).unwrap();
        assert_eq!(body["messages"][1]["content"], "Axe · 123 gold\nWhat next?");
        req.respond(tiny_http::Response::from_string(
            r#"{"choices":[{"message":{"content":"Stack now"}}]}"#,
        ))
        .unwrap();
    });
    let reply = ask("Axe · 123 gold".into(), "What next?".into(), cfg);
    mock.join().unwrap();
    assert_eq!(reply.unwrap(), "Stack now");
}
