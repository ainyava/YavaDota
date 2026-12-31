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
pub fn picks(draft: &V, side: &mut std::collections::BTreeSet<String>) {
    slots(draft, "pick", side)
}
pub fn bans(v: &V, game: &mut crate::live::Live) {
    for team in ["team2", "team3"] {
        slots(&v["draft"][team], "ban", &mut game.bans);
    }
}
fn slots(draft: &V, prefix: &str, side: &mut std::collections::BTreeSet<String>) {
    for (key, value) in draft.as_object().into_iter().flatten() {
        let Some(slot) = key.strip_prefix(prefix) else {
            continue;
        };
        let slot = slot
            .strip_suffix("_id")
            .or_else(|| slot.strip_suffix("_name"))
            .or_else(|| slot.strip_suffix("_class"))
            .unwrap_or(slot);
        if slot.parse::<u8>().is_err() {
            continue;
        }
        let raw = value.as_str().unwrap_or_default();
        let name = crate::builds::hero(raw);
        if !name.is_empty() {
            side.insert(name.into());
        } else if !key.ends_with("_class")
            && let Some(id) = value.as_u64().or_else(|| raw.parse().ok())
            && id != 0
            && let Some(hero) = crate::builds::HEROES
                .as_object()
                .unwrap()
                .values()
                .find(|h| h[0].as_u64() == Some(id))
            && let Some(name) = hero[1].as_str()
        {
            side.insert(name.into());
        }
    }
}

pub fn draft(v: &V, game: &mut crate::live::Live) {
    for (team, side) in [("team2", &mut game.allies), ("team3", &mut game.enemies)] {
        picks(&v["draft"][team], side);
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
