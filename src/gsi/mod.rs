pub mod models;
pub mod replay;
use super::{Msg, Sender};
use serde_json::Value as V;
pub fn status(v: &V) -> String {
    let t = v["map"]["clock_time"].as_i64().unwrap_or_default();
    let hero = v["hero"]["name"]
        .as_str()
        .unwrap_or("Draft")
        .trim_start_matches("npc_dota_hero_")
        .replace('_', " ");
    format!(
        "{}   {}{}:{:02}",
        hero.to_uppercase(),
        if t < 0 { "-" } else { "" },
        t.abs() / 60,
        t.abs() % 60
    )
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
            && r.body_length().is_some_and(|n| n <= 2097152)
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
pub fn spectator(v: &V) -> bool {
    ["hero", "player", "items"]
        .iter()
        .any(|k| ["team2", "team3"].iter().any(|t| v[*k][*t].is_object()))
}
pub fn draft(v: &V, game: &mut crate::live::Live) {
    for (team, side) in [("team2", &mut game.allies), ("team3", &mut game.enemies)] {
        for (key, value) in v["draft"][team].as_object().into_iter().flatten() {
            if !key.starts_with("pick") {
                continue;
            }
            let n = crate::builds::hero(value.as_str().unwrap_or(""));
            if !n.is_empty() {
                side.insert(n.into());
            } else if let Some(id) = value.as_u64()
                && let Some((_, n)) = crate::builds::roster().into_iter().find(|h| h.0 == id)
            {
                side.insert(n.into());
            }
        }
        for h in v["hero"][team]
            .as_object()
            .into_iter()
            .flat_map(|x| x.values())
        {
            let n = crate::builds::hero(h["name"].as_str().unwrap_or(""));
            if !n.is_empty() {
                side.insert(n.into());
            }
        }
    }
}

#[test]
fn spectator_lineups() {
    let v = serde_json::json!({"hero":{"team2":{"player0":{"name":"npc_dota_hero_axe"}}},"draft":{"team3":{"pick0_id":1}}});
    assert!(spectator(&v));
    let mut g = crate::live::Live::default();
    draft(&v, &mut g);
    assert!(g.allies.contains("Axe") && g.enemies.contains("Anti-Mage"));
}
