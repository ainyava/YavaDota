pub const RULES: [(&str, &str, &str, &str, &str); 8] = [
    (
        "Illusions",
        "Phantom Lancer, Naga Siren, Terrorblade",
        "Earthshaker / Axe",
        "Mjollnir",
        "Cast Static Charge on the frontliner before the swarm commits. Avoid single-target bursts until the real hero is identified.",
    ),
    (
        "Healing",
        "Huskar, Alchemist, Morphling",
        "Ancient Apparition / Axe",
        "Spirit Vessel",
        "Apply on the focus target after a dispel. A ranged core can consider Eye of Skadi instead.",
    ),
    (
        "Evasion",
        "Phantom Assassin, Windranger",
        "Lina / Lion",
        "Monkey King Bar",
        "Buy on a right-click core when misses cost kills. Early magic damage can delay this purchase.",
    ),
    (
        "Invisibility",
        "Riki, Bounty Hunter, Clinkz",
        "Slardar / Zeus",
        "Dust of Appearance",
        "Carry detection before leaving lane. Place sentries around objectives and fight inside their coverage.",
    ),
    (
        "Magic burst",
        "Lina, Zeus, Leshrac",
        "Anti-Mage / Pugna",
        "Pipe of Insight",
        "Coordinate one team barrier before the first volley. Consider BKB on a core that needs uninterrupted attacks.",
    ),
    (
        "Mobile cores",
        "Storm Spirit, Puck, Ember Spirit",
        "Disruptor / Silencer",
        "Orchid Malevolence",
        "Aim for a timing before defensive dispels. Chain silence with allied control instead of stacking both.",
    ),
    (
        "Physical dive",
        "Ursa, Sven, Lifestealer",
        "Winter Wyvern / Vengeful Spirit",
        "Force Staff",
        "Keep distance from the first jump and push an ally to safety. Ghost Scepter can protect a support.",
    ),
    (
        "Passives",
        "Bristleback, Spectre, Timbersaw",
        "Viper / Hoodwink",
        "Silver Edge",
        "Check whether the relevant passive can be broken. Coordinate damage during the break window.",
    ),
];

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
const MATCHUPS: &[(&str, &str, &str)] = &[
    (
        "Sniper|Drow Ranger|Arc Warden|Tinker|Zeus|Skywrath Mage|Shadow Fiend|Lina|Nature's Prophet|Clinkz",
        "Spectre|Storm Spirit|Spirit Breaker|Clockwerk|Primal Beast|Night Stalker|Phantom Assassin|Centaur Warrunner|Tusk|Queen of Pain|Riki|Puck|Faceless Void",
        "Gap close",
    ),
    (
        "Medusa|Wraith King|Storm Spirit|Morphling",
        "Anti-Mage|Phantom Lancer|Nyx Assassin",
        "Mana burn",
    ),
    (
        "Phantom Lancer|Naga Siren|Chaos Knight|Meepo|Broodmother|Terrorblade|Chen|Lycan|Beastmaster|Visage|Enigma",
        "Sven|Sand King|Leshrac|Ember Spirit|Jakiro|Winter Wyvern|Medusa|Underlord|Axe|Earthshaker|Kunkka|Luna|Crystal Maiden|Tidehunter|Gyrocopter",
        "Group damage",
    ),
    (
        "Anti-Mage|Queen of Pain|Weaver|Morphling|Slark|Faceless Void|Ember Spirit|Storm Spirit|Puck|Void Spirit|Juggernaut|Pangolier|Riki|Timbersaw",
        "Lion|Shadow Shaman|Legion Commander|Doom|Bane|Faceless Void|Axe|Beastmaster|Puck|Night Stalker",
        "Lockdown",
    ),
    (
        "Axe|Centaur Warrunner|Pudge|Underlord|Bristleback|Timbersaw|Dragon Knight|Primal Beast|Huskar|Spectre|Medusa|Lifestealer|Wraith King",
        "Ursa|Slark|Necrophos|Timbersaw|Undying|Lifestealer|Outworld Devourer",
        "Anti-tank",
    ),
    (
        "Faceless Void|Legion Commander|Axe|Batrider|Troll Warlord|Phantom Assassin|Sven|Ursa|Slardar",
        "Oracle|Dazzle|Shadow Demon|Winter Wyvern|Vengeful Spirit|Abaddon|Pugna",
        "Ally save",
    ),
    (
        "Enigma|Witch Doctor|Crystal Maiden|Bane|Pudge|Warlock|Sand King",
        "Silencer|Clockwerk|Spirit Breaker|Rubick|Vengeful Spirit|Doom|Spectre",
        "Spell disruption",
    ),
    (
        "Dazzle|Oracle|Necrophos|Io|Chen|Enchantress|Abaddon|Alchemist|Huskar|Morphling|Timbersaw|Omniknight|Largo|Undying",
        "Ancient Apparition",
        "Healing denial",
    ),
    (
        "Sven|Troll Warlord|Ursa|Lifestealer|Monkey King|Slark|Razor|Juggernaut",
        "Razor|Viper|Venomancer|Shadow Demon|Pugna|Lich|Drow Ranger",
        "Kiting",
    ),
];
const COMBOS: &[(&str, &str, &str)] = &[
    (
        "Faceless Void|Mars|Enigma|Magnus|Dark Seer|Axe|Tidehunter",
        "Snapfire|Invoker|Phoenix|Jakiro|Witch Doctor|Crystal Maiden|Lich|Gyrocopter|Zeus|Earthshaker",
        "Area combo",
    ),
    (
        "Tiny|Sven|Ursa|Slardar|Phantom Assassin|Troll Warlord|Juggernaut|Lifestealer|Monkey King",
        "Magnus|Io|Ogre Magi|Vengeful Spirit|Marci",
        "Attack buffs",
    ),
    (
        "Mirana|Lina|Leshrac|Kunkka|Hoodwink",
        "Bane|Shadow Demon|Naga Siren|Shadow Shaman|Lion|Centaur Warrunner",
        "Stun setup",
    ),
    (
        "Dazzle|Oracle|Io|Abaddon|Winter Wyvern",
        "Huskar|Slark|Ursa|Troll Warlord|Bristleback|Leshrac",
        "Sustain",
    ),
    (
        "Lifestealer",
        "Storm Spirit|Spirit Breaker|Puck|Slardar|Spectre",
        "Infest delivery",
    ),
];

fn counter(target: &str, answer: &str) -> Option<&'static str> {
    MATCHUPS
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
            if let Some((_, _, why)) = COMBOS.iter().find(|(a, b, _)| {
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
    for list in POSITIONS
        .iter()
        .map(|r| r.2)
        .chain(MATCHUPS.iter().chain(COMBOS).flat_map(|r| [r.0, r.1]))
    {
        for name in list.split('|') {
            assert!(names.contains(name), "{name}");
        }
    }
}
