use crate::V;
use std::sync::LazyLock;
static TALENTS: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/talents.json")).unwrap());
pub fn guide(v: &V, role: &str, risk: bool) -> Vec<String> {
    let h = &v["hero"];
    let lvl = h["level"].as_i64().unwrap_or(0);
    let mut result = vec![];
    let talents = TALENTS[h["name"].as_str().unwrap_or("")].as_array();
    if let Some(list) = talents {
        for (i, pair) in list.chunks_exact(2).enumerate() {
            let tier = 10 + i * 5;
            if (0..2).any(|j| h[format!("talent_{}", 2 * i + j)] == true) {
                continue;
            }
            let defensive = risk || role == "Support";
            let terms = if defensive {
                &[
                    "health", "armor", "range", "duration", "strength", "cooldown",
                ][..]
            } else {
                &["damage", "speed", "agility", "attack", "crit"][..]
            };
            let mut options: Vec<_> = pair.iter().filter_map(|x| x.as_str()).collect();
            options.sort_by_key(|s| !terms.iter().any(|w| s.to_lowercase().contains(w)));
            result.push(format!(
                "Lv {tier} · {}  /  {}",
                if tier as i64 <= lvl {
                    "Available tier"
                } else {
                    "Upcoming"
                },
                options.join(" vs ")
            ));
            break;
        }
    }
    let mut choices = vec![];
    for x in v["abilities"]
        .as_object()
        .into_iter()
        .flat_map(|a| a.values())
    {
        let Some(n) = x["name"].as_str() else {
            continue;
        };
        let rank = x["level"].as_i64().unwrap_or(0);
        if n.starts_with("special_bonus")
            || n == "generic_hidden"
            || x["is_hidden"] == true
            || n.contains("innate")
        {
            continue;
        }
        let ult = x["ultimate"] == true;
        if (ult && (rank >= 3 || lvl < 6 * (rank + 1)))
            || (!ult && (rank >= 4 || lvl < 2 * rank + 1))
        {
            continue;
        }
        let utility = [
            "heal", "stun", "shield", "blink", "hex", "call", "ward", "save",
        ]
        .iter()
        .any(|w| n.contains(w));
        let weight = if ult {
            100
        } else if (risk || role == "Support") && utility {
            20 + rank
        } else if lvl <= 4 && rank == 0 {
            10
        } else {
            rank
        };
        choices.push((weight, n, rank));
    }
    if let Some((_, n, r)) = choices.into_iter().max() {
        result.insert(
            0,
            format!(
                "Consider {} → rank {} if trainable",
                n.replace('_', " "),
                r + 1
            ),
        )
    }
    result
}
#[test]
fn learns_ultimate_and_skips_chosen_talents() {
    let v = serde_json::json!({"hero":{"name":"npc_dota_hero_axe","level":12,"talent_0":true},"abilities":{"ability5":{"name":"axe_culling_blade","ultimate":true,"level":1}}});
    let lines = guide(&v, "Core", false);
    assert!(lines[0].contains("rank 2"));
    assert!(lines[1].contains("Lv 15"));
}
