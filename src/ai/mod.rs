use serde_json::{Value as V, json};

pub enum Msg {
    State(V),
    Matchups(Result<crate::draft::MatchupStats, String>),
    Talk(bool),
    Build(u64, Result<Vec<String>, String>),
    Key(u32),
    Error(String),
    Meta(Result<(V, String), String>),
    Transcript(u64, String),
    Reply(u64, String),
    Sentence(u64, String),
    Answer(u64, Result<String, String>),
    Speech(u64, Result<String, String>),
}
pub fn meta() -> Result<(V, String), String> {
    use crate::providers::get;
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
pub fn start(
    tx: std::sync::mpsc::Sender<Msg>,
    epoch: u64,
    context: String,
    q: String,
    settings: super::Settings,
) {
    crate::spawn(tx.clone(), move || {
        let mut pending = String::new();
        let say = |s: &str| {
            if s.chars().any(char::is_alphanumeric) {
                let _ = tx.send(Msg::Sentence(epoch, s.trim().into()));
            }
        };
        let result = ask(context, q, settings, |answer, delta| {
            let _ = tx.send(Msg::Reply(epoch, answer.into()));
            pending.push_str(delta);
            sentences(&mut pending, say);
        });
        if result.is_ok() {
            say(&pending);
        }
        Msg::Answer(epoch, result)
    })
}

// Wait for whitespace after punctuation so split decimals stay together.
fn sentences(pending: &mut String, mut emit: impl FnMut(&str)) {
    let mut start = 0;
    let mut end = false;
    for (i, c) in pending.char_indices() {
        if c == '\n' || (end && c.is_whitespace()) {
            emit(&pending[start..i]);
            start = i + c.len_utf8();
        }
        end = matches!(c, '.' | '?' | '!' | '…' | '。' | '！' | '？')
            || (end && matches!(c, '"' | '”' | ')'));
    }
    pending.drain(..start);
}

pub(crate) fn ask(
    context: String,
    q: String,
    settings: super::Settings,
    update: impl FnMut(&str, &str),
) -> Result<String, String> {
    let base = settings.base;
    let model = settings.model;
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err("Use an HTTP(S) endpoint".into());
    }
    if model.trim().is_empty() {
        return Err("Choose a model in Settings".into());
    }
    let instruction = format!(
        "Tone: {}. Target {} words. {} Use recent_turns to resolve follow-ups.",
        settings.personality,
        settings.words,
        if settings.persian {
            "Answer in Persian with English hero and item names."
        } else {
            "Answer in English."
        }
    );
    let body = json!({"stream":true,"model":model,"messages":[{"role":"system","content":format!("{instruction} Coach Dota 2. Give a choice, timing and tradeoff. Tailor advice to current_enemy_heroes, including heroes no longer visible. Roster membership does not establish location or visibility. Use previous drafts only as historical context. Never infer current picks or match outcomes from history. Never assume hidden information or invent patch changes.")},{"role":"user","content":format!("{context}\n{q}")}]});
    let url = reqwest::Url::parse(&base).map_err(|_| "Invalid provider URL")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let client = if local {
        reqwest::blocking::Client::builder()
            .no_proxy()
            .build()
            .map_err(|e| e.to_string())?
    } else {
        crate::providers::CLIENT.clone()
    };
    let mut request = client
        .post(format!("{}/chat/completions", base.trim_end_matches('/')))
        .timeout(std::time::Duration::from_secs(60))
        .json(&body);
    if !settings.key.is_empty() {
        request = request.bearer_auth(settings.key)
    }
    let response = request.send().map_err(|e| e.without_url().to_string())?;
    read_reply(std::io::BufReader::new(response), update)
}

fn read_reply(
    mut reader: impl std::io::BufRead,
    mut update: impl FnMut(&str, &str),
) -> Result<String, String> {
    let mut answer = String::new();
    let mut line = String::new();
    let mut streaming = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        let row = line.trim();
        if row.is_empty()
            || row.starts_with(':')
            || row.starts_with("event:")
            || row.starts_with("id:")
            || row.starts_with("retry:")
        {
            continue;
        }
        let v: V = if let Some(data) = row.strip_prefix("data:") {
            streaming = true;
            if data.trim() == "[DONE]" {
                break;
            }
            serde_json::from_str(data).map_err(|e| e.to_string())?
        } else if !streaming {
            // Some compatible servers still return one JSON document.
            reader
                .read_to_string(&mut line)
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&line).map_err(|e| e.to_string())?
        } else {
            return Err("Invalid coaching stream".into());
        };
        if !v["error"].is_null() {
            return Err(format!("API error {}", v["error"]["message"]));
        }
        let choice = &v["choices"][0];
        if let Some(delta) = choice["delta"]["content"]
            .as_str()
            .or_else(|| choice["message"]["content"].as_str())
            .filter(|s| !s.is_empty())
        {
            answer.push_str(delta);
            update(&answer, delta);
        }
        if !streaming {
            break;
        }
    }
    if answer.trim().is_empty() {
        return Err("Empty coaching response".into());
    }
    Ok(answer)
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
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][1]["content"], "Axe · 123 gold\nWhat next?");
        req.respond(tiny_http::Response::from_string(
            r#"{"choices":[{"message":{"content":"Stack now"}}]}"#,
        ))
        .unwrap();
    });
    let reply = ask("Axe · 123 gold".into(), "What next?".into(), cfg, |_, _| {});
    mock.join().unwrap();
    assert_eq!(reply.unwrap(), "Stack now");
}

#[test]
fn streamed_sentences_preserve_split_decimals_and_tail() {
    let events = r#": heartbeat
data: {"choices":[{"delta":{"role":"assistant"}}]}

data: {"choices":[{"delta":{"content":"Wait 2."}}]}

data: {"choices":[{"delta":{"content":"5 seconds."}}]}

data: {"choices":[{"delta":{"content":" Go! Now"}}]}

data: [DONE]

"#;
    let mut pending = String::new();
    let mut spoken = Vec::new();
    let mut updates = Vec::new();
    let reply = read_reply(events.as_bytes(), |answer, delta| {
        updates.push(answer.to_owned());
        pending.push_str(delta);
        sentences(&mut pending, |s| spoken.push(s.to_owned()));
    })
    .unwrap();
    assert_eq!(
        updates,
        ["Wait 2.", "Wait 2.5 seconds.", "Wait 2.5 seconds. Go! Now"]
    );
    assert_eq!(spoken, ["Wait 2.5 seconds.", "Go!"]);
    assert_eq!(pending, "Now");
    assert_eq!(reply, updates[2]);
}

#[test]
fn stream_errors_are_not_spoken() {
    let error = read_reply(
        &b"data: {\"error\":{\"message\":\"offline\"}}\n"[..],
        |_, _| panic!(),
    )
    .unwrap_err();
    assert!(error.contains("offline"));
}
