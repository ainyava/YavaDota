use crate::draft::RULES;
use serde_json::Value as V;
use std::sync::LazyLock;
pub static HEROES: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/heroes.json")).unwrap());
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
    let v = crate::providers::get(&format!(
        "https://api.opendota.com/api/heroes/{id}/itemPopularity"
    ))?;
    rank(&v)
}
fn rank(v: &V) -> Result<Vec<String>, String> {
    let names: V = serde_json::from_str(include_str!("../../data/items.json")).unwrap();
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
    for (i, (threat, examples, picks, _item, _)) in RULES.iter().enumerate() {
        if has(enemies, examples) {
            let (core, supp, _) = crate::draft::DATA.items[i];
            let buy = name(if role == "Support" { supp } else { core });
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

pub static CATALOG: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/catalog.json")).unwrap());
pub fn key(name: &str) -> Option<&'static str> {
    CATALOG
        .as_object()?
        .iter()
        .find(|(_, v)| v[0] == name)
        .map(|(k, _)| k.as_str())
}
pub fn name(k: &str) -> &str {
    CATALOG[k][0].as_str().unwrap_or(k)
}
pub fn owned(v: &V) -> Vec<&str> {
    v["items"]
        .as_object()
        .into_iter()
        .flat_map(|x| x.values())
        .filter_map(|x| x["name"].as_str()?.strip_prefix("item_"))
        .collect()
}
pub fn credit(k: &str, bag: &mut Vec<&str>) -> i64 {
    if let Some(i) = bag.iter().position(|x| *x == k) {
        bag.remove(i);
        return CATALOG[k][1].as_i64().unwrap_or(0);
    }
    CATALOG[k][2]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
        .map(|part| credit(part, bag))
        .sum()
}
#[derive(serde::Serialize, Default)]
pub struct Route {
    pub title: String,
    pub items: Vec<String>,
    pub gap: i64,
    pub eta: Option<i64>,
    pub why: String,
}
pub fn utility<'a>(v: &'a V, team: &str) -> Vec<&'a str> {
    let mut team_items = vec![];

    {
        for slots in v["items"][team]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
        {
            for x in slots.as_object().into_iter().flat_map(|m| m.values()) {
                if let Some(k) = x["name"].as_str().and_then(|x| x.strip_prefix("item_"))
                    && matches!(
                        k,
                        "pipe"
                            | "crimson_guard"
                            | "spirit_vessel"
                            | "mekansm"
                            | "guardian_greaves"
                            | "vlads"
                    )
                {
                    team_items.push(k)
                }
            }
        }
    }
    team_items
}
pub fn routes(v: &V, plan: &crate::panels::Plan, role: &str, a: &str, e: &str) -> Vec<Route> {
    let bag = owned(v);
    let team_items = crate::live::team(&v["player"]["team_name"])
        .or_else(|| crate::live::team(&v["player"]["team"]))
        .map(|side| utility(v, if side { "team2" } else { "team3" }))
        .unwrap_or_default();
    let gold = v["player"]["gold"].as_i64().unwrap_or(0);
    let gpm = v["player"]["gpm"].as_i64().unwrap_or(0);
    let t = v["map"]["clock_time"].as_i64().unwrap_or(0);
    let support = role == "Support";
    let mut usual = vec![];
    for row in &plan.items {
        if row.starts_with("Start") || (row.starts_with("Early") && t > 900) {
            continue;
        }
        for label in row
            .split_once("   ")
            .map(|x| x.1)
            .unwrap_or("")
            .split(" · ")
        {
            if let Some(k) = key(label.split(" (").next().unwrap())
                && CATALOG[k][1].as_i64().unwrap_or(0) >= 900
                && (CATALOG[k][2].as_array().is_some_and(|x| !x.is_empty()) || k == "blink")
            {
                usual.push(k)
            }
        }
    }
    let mut defense = vec![];
    let mut offense = vec![];
    let mut reasons = vec![];
    for (i, r) in RULES.iter().enumerate() {
        if e.split(',')
            .any(|n| r.1.split(", ").any(|x| x.eq_ignore_ascii_case(n.trim())))
        {
            reasons.push(r.0);
            let (core, supp, protect) = crate::draft::DATA.items[i];
            let k = if support { supp } else { core };
            if protect || support {
                defense.push(k)
            } else {
                offense.push(k)
            }
        }
    }
    if a.split(", ")
        .any(|h| matches!(h, "Sniper" | "Drow Ranger" | "Enigma" | "Crystal Maiden"))
    {
        defense.push("force_staff");
        reasons.push("protect backline")
    }
    if support {
        usual.extend(["arcane_boots", "glimmer_cape", "force_staff"]);
        defense.extend(["glimmer_cape", "force_staff", "ghost"]);
        offense.extend(["urn_of_shadows", "spirit_vessel", "blink", "sheepstick"])
    } else {
        usual.extend([
            "power_treads",
            "black_king_bar",
            "blink",
            "ultimate_scepter",
        ]);
        defense.extend(["black_king_bar", "sphere", "heart"]);
        offense.extend(["blink", "orchid", "sheepstick"])
    }
    let deaths = v["player"]["deaths"].as_i64().unwrap_or_default();
    let behind = t >= 600 && gpm > 0 && gpm < if support { 260 } else { 400 };
    let trouble = deaths >= 3 || v["hero"]["alive"] == false || v["hero"]["stunned"] == true;
    if trouble || behind {
        defense.insert(
            0,
            if support {
                "glimmer_cape"
            } else {
                "black_king_bar"
            },
        );
        reasons.push(if behind {
            "low GPM"
        } else {
            "death or control pressure"
        });
    }
    let why = reasons.join(", ");
    let mut result = vec![];
    for (title, pool, reason) in [
        (
            "Standard",
            usual,
            if plan.items.is_empty() {
                "Role fallback"
            } else {
                "Popular upgrades + role"
            },
        ),
        ("Survive", defense, "Escape or absorb pressure"),
        ("Pressure", offense, "Initiate and disable"),
    ] {
        let mut items = Vec::new();
        for k in pool {
            if team_items.contains(&k)
                || bag.contains(&k)
                || items.contains(&k)
                || CATALOG[k].is_null()
                || (k.ends_with("boots") || k == "power_treads")
                    && bag
                        .iter()
                        .any(|b| *b == "power_treads" || b.ends_with("_boots"))
            {
                continue;
            }
            if bag.iter().any(|b| {
                CATALOG[*b][2]
                    .as_array()
                    .is_some_and(|parts| parts.iter().any(|p| p == k))
            }) {
                continue;
            }
            items.push(k);
            if items.len() == 3 {
                break;
            }
        }
        if let Some(k) = items.first() {
            let gap =
                (CATALOG[*k][1].as_i64().unwrap_or_default() - credit(k, &mut bag.clone()) - gold)
                    .max(0);
            result.push(Route {
                title: title.into(),
                items: items.iter().map(|k| name(k).to_string()).collect(),
                gap,
                eta: (gpm > 0).then(|| (gap * 60 + gpm - 1) / gpm),
                why: if title != "Standard" && !why.is_empty() {
                    format!("{reason} · {why}")
                } else {
                    reason.into()
                },
            });
        }
    }
    if trouble || behind {
        result.sort_by_key(|r| r.title != "Survive");
        if behind && let Some(first) = result.first() {
            let cheaper = ["glimmer_cape", "force_staff", "ghost", "cloak"]
                .into_iter()
                .filter(|k| !bag.contains(k))
                .map(|k| {
                    (
                        k,
                        (CATALOG[k][1].as_i64().unwrap_or_default()
                            - credit(k, &mut bag.clone())
                            - gold)
                            .max(0),
                    )
                })
                .find(|(k, gap)| *gap < first.gap && CATALOG[*k][1].is_number());
            if let Some((k, gap)) = cheaper {
                result.insert(
                    1,
                    Route {
                        title: "Budget".into(),
                        items: vec![name(k).into()],
                        gap,
                        eta: Some((gap * 60 + gpm - 1) / gpm),
                        why: "Lower gold gap if the first defensive timing is too far away".into(),
                    },
                );
            }
        }
    }
    if !team_items.is_empty() {
        for r in &mut result {
            r.why += &format!(
                " · skipped team utility: {}",
                team_items
                    .iter()
                    .map(|k| name(k))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }
    result
}
#[test]
fn components_once() {
    let mut bag = vec!["ogre_axe"];
    assert_eq!(credit("black_king_bar", &mut bag), 1000);
    assert!(bag.is_empty())
}
#[test]
fn adapts_to_owned_components() {
    let mut v = serde_json::json!({"map":{"clock_time":660},"player":{"gold":1000,"gpm":500},"items":{"slot0":{"name":"item_ogre_axe"}}});
    let plan = crate::panels::Plan::default();
    let r = routes(&v, &plan, "Core", "Sniper", "Zeus");
    assert_eq!(r[1].items[0], "Black King Bar");
    assert_eq!(r[1].gap, 2050);
    assert!(r[1].items.contains(&"Force Staff".into()));
    v["items"]["slot0"]["name"] = serde_json::json!("item_black_king_bar");
    assert!(
        !routes(&v, &plan, "Core", "Sniper", "Zeus")[1]
            .items
            .contains(&"Black King Bar".into())
    );
}
#[test]
fn team_utility_uses_only_selected_side() {
    let v = serde_json::json!({"player":{"team":2},"items":{"team2":{"player0":{"slot0":{"name":"item_pipe"}}},"team3":{"player1":{"slot1":{"name":"item_crimson_guard"}}}}});
    assert_eq!(utility(&v, "team2"), vec!["pipe"]);
    let paths = routes(&v, &Default::default(), "Support", "", "Zeus");
    assert!(
        paths
            .iter()
            .all(|r| !r.items.contains(&"Pipe of Insight".into()))
    );
}
