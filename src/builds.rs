use crate::draft::RULES;
use serde_json::Value as V;
use std::{process::Command, sync::LazyLock};
static HEROES: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../data/heroes.json")).unwrap());
pub fn hero(raw: &str) -> &'static str {
    HEROES[raw][1].as_str().unwrap_or_default()
}
pub fn roster() -> Vec<(u64, &'static str)> {
    let mut v: Vec<_> = HEROES
        .as_object()
        .unwrap()
        .values()
        .filter_map(|h| Some((h[0].as_u64()?, h[1].as_str()?)))
        .collect();
    v.sort_by_key(|h| h.1);
    v
}
pub fn popular(id: u64) -> Result<Vec<String>, String> {
    let raw = crate::io::run(Command::new("curl").args([
        "-fsS",
        "-m",
        "12",
        &format!("https://api.opendota.com/api/heroes/{id}/itemPopularity"),
    ]))?;
    let v: V = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    rank(&v)
}
fn rank(v: &V) -> Result<Vec<String>, String> {
    let names: V = serde_json::from_str(include_str!("../data/items.json")).unwrap();
    let mut out = vec![];
    for (title, key) in [
        ("Start", "start"),
        ("Early", "early"),
        ("Mid", "mid"),
        ("Late", "late"),
    ] {
        let mut rows: Vec<_> = v[format!("{key}_game_items")]
            .as_object()
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|(id, n)| Some((n.as_u64()?, names[id].as_str()?)))
            .collect();
        rows.sort_unstable_by(|a, b| b.cmp(a));
        if !rows.is_empty() {
            out.push(format!(
                "{title}   {}",
                rows.iter()
                    .take(4)
                    .map(|(n, item)| format!("{item} ({n})"))
                    .collect::<Vec<_>>()
                    .join(" · ")
            ))
        }
    }
    if out.is_empty() {
        Err("No popularity data available".into())
    } else {
        Ok(out)
    }
}
pub fn advice(allies: &str, enemies: &str, role: &str) -> Vec<String> {
    let has = |team: &str, names: &str| {
        team.split(',').any(|h| {
            names
                .split(',')
                .any(|n| !h.trim().is_empty() && n.trim().eq_ignore_ascii_case(h.trim()))
        })
    };
    let mut tips = vec![];
    for (i, (threat, examples, picks, item, _)) in RULES.iter().enumerate() {
        if has(enemies, examples) {
            let buy = match (role, i) {
                ("Support", 0) => "Crimson Guard on a durable ally",
                ("Support", 2) => "Glimmer Cape to protect your damage dealer",
                ("Support", 5) => "Eul's Scepter to interrupt escapes",
                ("Support", 7) => "Force Staff to kite",
                ("Core", 1) => "Eye of Skadi",
                ("Core", 4) => "Black King Bar",
                _ => item,
            };
            tips.push(format!("{threat} · {buy}. Draft options: {picks}."));
        }
    }
    if has(allies, "Enigma,Crystal Maiden,Witch Doctor,Shadow Shaman") {
        tips.push(
            "Protect allied channels with Glimmer Cape. Save it for the first interrupt attempt."
                .into(),
        )
    }
    if has(allies, "Drow Ranger,Sniper,Muerta") {
        tips.push("Force Staff can restore distance for your ranged carry after a dive.".into())
    }
    if has(allies, "Axe,Centaur Warrunner,Slardar,Mars") {
        tips.push(
            "Coordinate Pipe or Crimson Guard with your frontline before buying a duplicate aura."
                .into(),
        )
    }
    if has(allies, "Luna,Terrorblade,Naga Siren,Beastmaster") {
        tips.push(
            "Consider Vladmir's Offering on an aura carrier for grouped physical pushes.".into(),
        )
    }
    tips
}
#[test]
fn stages() {
    assert!(
        rank(&serde_json::json!({"mid_game_items":{"1":42,"29":3}})).unwrap()[0]
            .starts_with("Mid   Blink Dagger (42)")
    );
}
#[test]
fn both_teams() {
    assert_eq!(advice("Sniper", "Riki", "Support").len(), 2)
}
