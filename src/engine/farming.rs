use crate::{Settings, V, live::time};
pub fn route(v: &V, s: &Settings, risk: bool) -> Vec<String> {
    let t = v["map"]["clock_time"].as_i64().unwrap_or(0).max(0);
    let h = &v["hero"];
    if h["alive"] == false {
        return vec!["Use respawn time to check the next safe wave and TP destination.".into()];
    }
    let zone = match (h["xpos"].as_i64(), h["ypos"].as_i64()) {
        (Some(x), Some(y)) if (x - y).abs() < 1600 => "mid corridor",
        (Some(x), Some(y)) if y > x => "top side",
        (Some(_), Some(_)) => "bottom side",
        _ => "current area",
    };
    let next = if t % 60 > s.pull - 5 {
        t / 60 + 1
    } else {
        t / 60
    };
    let pull = (next.max(1)) * 60 + s.pull;
    let low = h["health_percent"].as_i64().is_some_and(|n| n < 35);
    let step = if risk || low {
        "Back toward allied vision. Skip exposed camps and recover."
    } else if s.role == "Support" {
        "Leave the wave to your core. Scout a nearby pull and cover the approach."
    } else if t < 600 {
        "Secure the ranged creep, then clear the nearest safe small camp if the wave is pushed."
    } else {
        "Push one protected wave and clear camps toward the next team objective."
    };
    vec![
        format!("Now · {zone} · {step}"),
        format!(
            "{} · Approach a safe camp and check its spawn box.",
            time(pull - 6)
        ),
        format!(
            "{} · Pull outward if safe. Keep all units out through {}.",
            time(pull),
            time(pull / 60 * 60 + 60)
        ),
    ]
}
#[test]
fn risk_overrides_farm() {
    let v = serde_json::json!({"map":{"clock_time":239},"hero":{"xpos":1500,"ypos":-2000}});
    let r = route(&v, &Settings::default(), true);
    assert!(r[0].contains("Skip exposed"));
    assert!(r[2].contains("04:53"));
}
