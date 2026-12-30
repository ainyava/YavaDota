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
pub fn inventory(v: &V) -> String {
    v["items"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|x| x["name"].as_str())
        .filter(|x| *x != "empty")
        .map(|x| x.trim_start_matches("item_"))
        .collect::<Vec<_>>()
        .join(", ")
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
