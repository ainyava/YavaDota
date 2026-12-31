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

#[test]
fn replay_drives_adaptive_recommendations() {
    use crate::*;
    let (tx, rx) = channel();
    play(File::open("tests/fixtures/death.jsonl").unwrap(), tx).unwrap();
    let mut game = live::Live::default();
    let mut analysis = Analysis::default();
    let mut state = V::Null;
    while let Ok(Msg::State(v)) = rx.recv() {
        game.update(&v);
        analysis.observe(&v, &mut game, &Settings::default(), None);
        state = v;
    }
    assert_eq!(analysis.disabled_deaths, 1);
    assert!(analysis.review.join(" ").contains("Blink Dagger"));
    let paths = builds::routes(&state, &Default::default(), "Core", "", "Zeus");
    assert_eq!(paths[0].title, "Survive");
    assert_eq!(paths[1].title, "Budget");
    assert!(paths[1].gap < paths[0].gap);
}
