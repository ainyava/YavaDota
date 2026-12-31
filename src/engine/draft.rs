use std::{collections::BTreeMap, sync::LazyLock};
type Interaction = (&'static str, &'static str, &'static str);
#[derive(Deserialize)]
pub struct Rules {
    pub patch: &'static str,
    #[serde(borrow)]
    pub rules: [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ); 8],
    pub items: [(&'static str, &'static str, bool); 8],
    matchups: Vec<Interaction>,
    combos: Vec<Interaction>,
    traits: BTreeMap<&'static str, &'static str>,
}
pub static DATA: LazyLock<Rules> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../data/rules.json")).unwrap());
pub static RULES: LazyLock<Threats> = LazyLock::new(|| DATA.rules);
type Threats = [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
); 8];

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    #[default]
    Carry,
    Mid,
    Offlane,
    SoftSupport,
    HardSupport,
}
use Position::*;
pub const POSITIONS: [(Position, &str, &str); 5] = [
    (
        Carry,
        "1 Carry",
        "Anti-Mage|Bloodseeker|Drow Ranger|Juggernaut|Morphling|Shadow Fiend|Phantom Lancer|Razor|Sven|Tiny|Windranger|Riki|Sniper|Faceless Void|Wraith King|Phantom Assassin|Templar Assassin|Luna|Dragon Knight|Nature's Prophet|Lifestealer|Clinkz|Weaver|Spectre|Ursa|Gyrocopter|Alchemist|Chaos Knight|Lone Druid|Slark|Medusa|Troll Warlord|Bristleback|Terrorblade|Monkey King|Muerta|Kez|Naga Siren|Meepo|Arc Warden",
    ),
    (
        Mid,
        "2 Mid",
        "Puck|Storm Spirit|Ember Spirit|Void Spirit|Zeus|Lina|Leshrac|Queen of Pain|Shadow Fiend|Invoker|Sniper|Viper|Dragon Knight|Pugna|Huskar|Outworld Devourer|Kunkka|Templar Assassin|Tiny|Windranger|Razor|Death Prophet|Necrophos|Tinker|Batrider|Meepo|Arc Warden|Pangolier|Primal Beast|Monkey King|Broodmother|Visage|Earthshaker|Bex",
    ),
    (
        Offlane,
        "3 Offlane",
        "Axe|Slardar|Tidehunter|Timbersaw|Bristleback|Underlord|Centaur Warrunner|Magnus|Mars|Legion Commander|Doom|Dark Seer|Beastmaster|Sand King|Enigma|Brewmaster|Night Stalker|Lycan|Abaddon|Primal Beast|Dawnbreaker|Pangolier|Razor|Viper|Necrophos|Death Prophet|Dragon Knight|Visage|Pudge|Spirit Breaker|Earthshaker|Broodmother|Kunkka",
    ),
    (
        SoftSupport,
        "4 Support",
        "Earthshaker|Hoodwink|Lion|Vengeful Spirit|Mirana|Pudge|Tiny|Shadow Shaman|Clockwerk|Bounty Hunter|Spirit Breaker|Rubick|Nyx Assassin|Tusk|Skywrath Mage|Techies|Earth Spirit|Phoenix|Dark Willow|Snapfire|Marci|Muerta|Batrider|Pugna|Zeus|Keeper of the Light|Venomancer|Windranger|Shadow Demon|Grimstroke|Silencer|Ancient Apparition|Winter Wyvern|Disruptor",
    ),
    (
        HardSupport,
        "5 Hard supp.",
        "Ancient Apparition|Disruptor|Silencer|Winter Wyvern|Vengeful Spirit|Bane|Crystal Maiden|Lion|Shadow Shaman|Witch Doctor|Lich|Warlock|Dazzle|Omniknight|Enchantress|Jakiro|Chen|Shadow Demon|Treant Protector|Ogre Magi|Undying|Keeper of the Light|Io|Abaddon|Elder Titan|Phoenix|Oracle|Grimstroke|Snapfire|Ring Master|Largo|Venomancer|Clockwerk",
    ),
];

#[derive(Default, Serialize, Deserialize)]
pub struct Pools {
    #[serde(default)]
    pub comfort: BTreeMap<String, String>,
    #[serde(skip)]
    pub compare: [String; 2],
    #[serde(skip)]
    pub stats: MatchupStats,
    #[serde(skip)]
    pub note: String,
    #[serde(skip)]
    pub history: BTreeMap<String, (i64, i64, i64)>,
    pub position: Position,
    pub heroes: [BTreeSet<String>; 5],
    #[serde(skip)]
    pub search: String,
    #[serde(skip)]
    pub error: String,
}
impl Pools {
    pub fn load() -> Self {
        std::fs::read(crate::settings::path().with_file_name("pools.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&mut self) {
        let path = crate::settings::path().with_file_name("pools.json");
        let result = std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(path, serde_json::to_vec(self)?));
        self.error = result
            .err()
            .map(|e| format!("Pool changes unsaved: {e}"))
            .unwrap_or_default();
    }
}

pub struct Pick {
    pub name: &'static str,
    pub score: i32,
    pub reasons: Vec<String>,
    pub personal: bool,
    pub standard: bool,
}

fn contains(list: &str, name: &str) -> bool {
    list.split('|').any(|h| h.eq_ignore_ascii_case(name))
}

// Targets, answers, and the mechanism behind the matchup.

pub(crate) fn counter(target: &str, answer: &str) -> Option<&'static str> {
    DATA.matchups
        .iter()
        .find(|(t, a, _)| contains(t, target) && contains(a, answer))
        .map(|r| r.2)
        .or_else(|| {
            RULES
                .iter()
                .find(|(_, t, a, _, _)| {
                    t.split(", ").any(|h| h.eq_ignore_ascii_case(target))
                        && a.split(" / ").any(|h| h.eq_ignore_ascii_case(answer))
                })
                .map(|r| r.0)
        })
}

pub fn rank(
    pools: &Pools,
    allies: &[String],
    enemies: &[String],
    bans: &BTreeSet<String>,
) -> Vec<Pick> {
    let i = pools.position as usize;
    let mut picks = Vec::new();
    for (_, name) in crate::builds::roster() {
        let personal = pools.heroes[i].contains(name);
        let standard = contains(POSITIONS[i].2, name);
        if !(personal || standard)
            || bans.contains(name)
            || allies
                .iter()
                .chain(enemies)
                .any(|h| h.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let mut score = 0;
        let mut reasons = vec![];
        for enemy in enemies {
            if let Some(why) = counter(enemy, name) {
                score += 3;
                reasons.push(format!("+ {why} · {enemy}"));
            }
            if let Some(why) = counter(name, enemy) {
                score -= 3;
                reasons.push(format!("− {enemy} · {why}"));
            }
        }
        for ally in allies {
            if let Some((_, _, why)) = DATA.combos.iter().find(|(a, b, _)| {
                contains(a, ally) && contains(b, name) || contains(b, ally) && contains(a, name)
            }) {
                score += 2;
                reasons.push(format!("+ {why} with {ally}"));
            }
        }
        picks.push(Pick {
            name,
            score,
            reasons,
            personal,
            standard,
        });
    }
    picks.sort_by_key(|p| std::cmp::Reverse(p.score));
    picks
}

#[test]
fn live_pool_ranking() {
    let mut game = crate::live::Live::default();
    game.update(&serde_json::json!({"player":{"team":3},"draft":{"team2":{"pick0_id":12,"ban0_id":7},"team3":{"pick0_id":97}}}));
    let mut pools = Pools {
        position: Offlane,
        ..Default::default()
    };
    pools.heroes[2] = ["Axe", "Earthshaker", "Magnus", "Phantom Lancer", "Lion"]
        .map(String::from)
        .into();
    let pools: Pools = serde_json::from_slice(&serde_json::to_vec(&pools).unwrap()).unwrap();
    let picks = rank(
        &pools,
        &game.allies.into_iter().collect::<Vec<_>>(),
        &game.enemies.into_iter().collect::<Vec<_>>(),
        &game.bans,
    );
    let personal: Vec<_> = picks
        .iter()
        .filter(|p| p.personal)
        .map(|p| p.name)
        .collect();
    assert_eq!(personal, ["Axe", "Lion"]);
    assert!(pools.heroes[0].is_empty());
}
#[test]
fn combo_and_risk_change_rank() {
    let pools = Pools::default();
    let score = |enemy: &str| {
        rank(
            &pools,
            &["Magnus".into()],
            &[enemy.into()],
            &BTreeSet::new(),
        )
        .into_iter()
        .find(|p| p.name == "Sven")
        .unwrap()
        .score
    };
    assert_eq!(score("phantom lancer"), 5);
    assert_eq!(score("Winter Wyvern"), -1);
}
#[test]
fn draft_names_match_catalog() {
    let names: BTreeSet<_> = crate::builds::roster()
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    for list in POSITIONS.iter().map(|r| r.2).chain(
        DATA.matchups
            .iter()
            .chain(&DATA.combos)
            .flat_map(|r| [r.0, r.1]),
    ) {
        for name in list.split('|') {
            assert!(names.contains(name), "{name}");
        }
    }
}

fn count(team: &[String], tag: &str) -> usize {
    team.iter()
        .filter(|n| contains(DATA.traits[tag], n))
        .count()
}
pub fn gaps(team: &[String]) -> Vec<&'static str> {
    let mut missing: Vec<_> = [
        "initiation",
        "frontline",
        "lockdown",
        "saves",
        "wave clear",
        "tower damage",
    ]
    .into_iter()
    .filter(|k| count(team, k) == 0)
    .collect();
    for (a, b) in [
        ("physical", "magical"),
        ("magical", "physical"),
        ("late", "early"),
    ] {
        if count(team, a) >= 2 && count(team, b) == 0 {
            missing.push(b)
        }
    }
    missing
}
pub fn enrich(picks: &mut [Pick], pools: &Pools, a: &[String], e: &[String]) {
    let missing = gaps(a);
    let lane = match pools.position as usize {
        0 | 4 => [2, 3],
        1 => [1, 1],
        _ => [0, 4],
    };
    for p in picks.iter_mut() {
        let n = p.name;
        let mut add = |score: i32, label: String| {
            p.score += score;
            p.reasons.push(format!("{score:+} {label}"));
        };
        if !a.is_empty() {
            for k in missing
                .iter()
                .filter(|k| contains(DATA.traits[*k], n))
                .take(2)
            {
                add(1, k.to_string())
            }
            if count(a, "late") >= 1 && contains(DATA.traits["late"], n) {
                add(-2, "competes for farm".into())
            }
        }
        if let Some(tag) = pools.comfort.get(n) {
            add(
                match tag.as_str() {
                    "Comfort" => 2,
                    "Experimental" => -1,
                    _ => 0,
                },
                tag.clone(),
            )
        }
        if let Some(&(games, w, total)) = pools.history.get(n) {
            add(
                i32::from(games >= 5)
                    + if total >= 10 {
                        (2 * w - total).signum() as i32
                    } else {
                        0
                    },
                format!("{games} games · {w}/{total} known wins"),
            )
        }
        let mut covered = 0;
        for enemy in e {
            let delta =
                i32::from(counter(enemy, n).is_some()) - i32::from(counter(n, enemy).is_some());
            let mut known = counter(enemy, n).is_some() || counter(n, enemy).is_some();
            if delta != 0 && lane.iter().any(|&i| contains(POSITIONS[i].2, enemy)) {
                add(delta, format!("possible lane vs {enemy}"))
            }
            if let Some(&(wins, games)) = pools.stats.get(&(n.into(), enemy.to_lowercase()))
                && games >= 100
            {
                known = true;
                let rate = wins * 100 / games;
                add(
                    if rate >= 53 {
                        1
                    } else if rate <= 47 {
                        -1
                    } else {
                        0
                    },
                    format!("{rate}% vs {enemy} · {games} games"),
                )
            }
            covered += usize::from(known);
        }
        p.reasons.push(format!(
            "Coverage {covered}/{}{}",
            e.len(),
            if covered == 0 { " · unknown" } else { "" }
        ));
    }
    picks.sort_by_key(|p| std::cmp::Reverse(p.score))
}
pub type MatchupStats = BTreeMap<(String, String), (i64, i64)>;
pub fn matchups(enemies: Vec<String>) -> Result<MatchupStats, String> {
    let roster = crate::builds::roster();
    let mut out = BTreeMap::new();
    for enemy in enemies.iter().take(5) {
        if let Some((id, _)) = roster.iter().find(|(_, n)| n.eq_ignore_ascii_case(enemy)) {
            let rows = crate::providers::get(&format!(
                "https://api.opendota.com/api/heroes/{id}/matchups"
            ))?;
            for row in rows.as_array().ok_or("Unexpected matchup data")? {
                if let Some((_, hero)) = roster.iter().find(|(i, _)| row["hero_id"] == *i)
                    && let (Some(g), Some(w)) = (row["games_played"].as_i64(), row["wins"].as_i64())
                    && (0..=g).contains(&w)
                {
                    out.insert((hero.to_string(), enemy.to_lowercase()), (g - w, g));
                }
            }
        }
    }
    Ok(out)
}

#[test]
fn personal_and_statistical_evidence() {
    let mut p = Pools::default();
    p.comfort.insert("Sven".into(), "Comfort".into());
    p.stats
        .insert(("Sven".into(), "phantom lancer".into()), (60, 100));
    let e = ["Phantom Lancer".into()];
    let mut picks = rank(&p, &[], &e, &BTreeSet::new());
    enrich(&mut picks, &p, &[], &e);
    let s = picks.iter().find(|x| x.name == "Sven").unwrap();
    assert!(s.score >= 6);
    assert!(s.reasons.join(" ").contains("Coverage 1/1"));
    for (core, supp, _) in DATA.items {
        for k in [core, supp] {
            assert!(crate::builds::CATALOG[k][1].is_number(), "{k}")
        }
    }
}
