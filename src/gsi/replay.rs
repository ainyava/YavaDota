// Local, opt-in JSONL captures. Omit account, chat, auth and provider data.
use crate::V;
use std::{
    fs::File,
    io::{BufRead, Write},
    time::Duration,
};
pub fn record(f: &mut File, v: &V) -> std::io::Result<()> {
    let mut out = crate::live::snapshot(v);
    for key in ["hero", "abilities", "items", "minimap", "events"] {
        out[key] = v[key].clone()
    }
    for key in ["game_time", "matchid"] {
        out["map"][key] = v["map"][key].clone()
    }
    writeln!(f, "{out}")
}
pub fn play(file: File, tx: crate::Sender<crate::Msg>) -> Result<(), String> {
    let mut prev = None;
    for row in std::io::BufReader::new(file).lines() {
        let v: V =
            serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if !v["map"].is_object() {
            return Err("Expected GSI map".into());
        }
        let now = v["map"]["game_time"]
            .as_i64()
            .or_else(|| v["map"]["clock_time"].as_i64());
        if let Some((a, b)) = prev.zip(now) {
            let delta: i64 = b - a;
            std::thread::sleep(Duration::from_millis(delta.clamp(0, 5) as u64 * 1000))
        }
        prev = now;
        tx.send(crate::Msg::State(v)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
