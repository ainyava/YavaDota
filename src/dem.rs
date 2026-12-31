mod coach;
use crate::{GOLD, M, builds, eg};
use source2_demo::{
    prelude::*,
    proto::{CMsgDotaCombatLogEntry, DotaCombatlogTypes},
};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    thread,
};

#[derive(Default)]
pub struct Review {
    path: String,
    coach: coach::Coach,
    worker: Option<thread::JoinHandle<Result<Report, String>>>,
    result: Option<Result<Report, String>>,
}

#[derive(Default)]
struct Report {
    summary: String,
    teams: [Vec<String>; 2],
    deaths: Vec<Death>,
    purchases: Vec<Purchase>,
}

struct Purchase {
    hero: String,
    item: String,
    seconds: Option<u32>,
}

struct Death {
    seconds: Option<u32>,
    victim: String,
    attacker: String,
}

fn display_name(name: &str) -> String {
    match builds::hero(name) {
        "" if name.is_empty() => "Unknown".into(),
        "" => name.trim_start_matches("npc_dota_").replace('_', " "),
        hero => hero.into(),
    }
}

fn hero_death(log: &CMsgDotaCombatLogEntry) -> bool {
    log.r#type() == DotaCombatlogTypes::DotaCombatlogDeath
        && log.is_target_hero()
        && !log.is_target_illusion()
}

#[observer]
#[uses_combat_log]
impl Report {
    #[on_combat_log]
    fn combat(&mut self, entry: &CombatLogEntry) -> ObserverResult {
        let log = entry.log();
        let seconds = log
            .timestamp
            .filter(|t| t.is_finite() && *t >= 0.)
            .map(|t| t as u32);
        if log.r#type() == DotaCombatlogTypes::DotaCombatlogPurchase
            && let (Ok(hero), Ok(item)) = (entry.target_name(), entry.value_name())
        {
            self.purchases.push(Purchase {
                hero: display_name(hero),
                item: builds::name(item.trim_start_matches("item_")).to_owned(),
                seconds,
            });
        } else if hero_death(log) {
            self.deaths.push(Death {
                seconds,
                victim: display_name(entry.target_name().unwrap_or_default()),
                attacker: display_name(entry.attacker_name().unwrap_or_default()),
            });
        }
        Ok(())
    }
}

fn parse(input: impl Read + Seek) -> Result<Report, String> {
    let mut parser =
        Parser::from_reader(input).map_err(|e| format!("Cannot read Source 2 replay — {e}"))?;
    let report = parser.register_observer::<Report>();
    {
        let info = parser.replay_info();
        let dota = info
            .game_info
            .as_ref()
            .and_then(|g| g.dota.as_ref())
            .ok_or("Missing Dota match information")?;
        let winner = match dota.game_winner() {
            2 => "Radiant won",
            3 => "Dire won",
            _ => "Winner unknown",
        };
        let mut r = report.borrow_mut();
        r.summary = format!(
            "Match {} · {winner} · Replay {}",
            dota.match_id(),
            time(info.playback_time.map(|t| t as u32))
        );
        for player in &dota.player_info {
            if let team @ (2 | 3) = player.game_team() {
                r.teams[(team - 2) as usize].push(display_name(player.hero_name()));
            }
        }
    }
    parser
        .run_to_end()
        .map_err(|e| format!("Cannot parse combat log — {e}"))?;
    let mut r = report.take();
    r.deaths.sort_by_key(|d| d.seconds.unwrap_or(u32::MAX));
    r.purchases.sort_by_key(|p| p.seconds.unwrap_or(u32::MAX));
    Ok(r)
}

fn time(seconds: Option<u32>) -> String {
    seconds.map_or_else(|| "—".into(), |s| format!("{}:{:02}", s / 60, s % 60))
}

impl Review {
    pub fn show(&mut self, u: &mut eg::Ui, settings: &crate::Settings) {
        u.colored_label(M, "DOTA REPLAY");
        if self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            self.result = Some(
                self.worker
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err("Replay parser failed".into())),
            );
        }
        if self.worker.is_some() {
            u.spinner();
            u.label("Reading replay…");
            u.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        if let Some(path) = u.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            self.path = path.display().to_string();
        }
        u.horizontal(|u| {
            u.add(
                eg::TextEdit::singleline(&mut self.path)
                    .hint_text("Drop a .dem or paste its path")
                    .desired_width((u.available_width() - 85.).max(60.)),
            );
            if u.add_enabled(!self.path.trim().is_empty(), eg::Button::new("Analyze"))
                .clicked()
            {
                let path = self.path.trim().trim_matches('"').to_owned();
                self.result = None;
                self.coach = Default::default();
                self.worker = Some(thread::spawn(move || {
                    let file = File::open(path).map_err(|e| e.to_string())?;
                    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
                        return Err("Select a regular .dem file".into());
                    }
                    parse(BufReader::new(file))
                }));
            }
        });
        let Some(result) = &self.result else { return };
        match result {
            Err(e) => {
                u.colored_label(GOLD, e);
            }
            Ok(r) => {
                u.strong(&r.summary);
                for (side, names) in ["Radiant", "Dire"].iter().zip(&r.teams) {
                    let heroes = names
                        .iter()
                        .map(|name| {
                            let count = r.deaths.iter().filter(|d| &d.victim == name).count();
                            format!("{name} ({count})")
                        })
                        .collect::<Vec<_>>();
                    u.label(format!("{side} · {}", heroes.join(", ")));
                }
                self.coach.show(u, r, settings);
                if r.deaths.is_empty() {
                    u.weak("No hero deaths found in the combat log.");
                } else {
                    u.label(format!(
                        "{} observed hero deaths · counts in parentheses",
                        r.deaths.len()
                    ));
                    eg::ScrollArea::vertical()
                        .id_salt("death_log")
                        .max_height(180.)
                        .show(u, |u| {
                            u.weak("Combat log time · attacker → victim");
                            for d in &r.deaths {
                                u.label(format!(
                                    "{}   {} → {}",
                                    time(d.seconds),
                                    d.attacker,
                                    d.victim
                                ));
                            }
                        });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_source2_match_info() {
        // File info at byte 16, containing game_info.dota with match 42 and winner 2.
        let mut bytes = b"PBDEMS2\0\x10\0\0\0\0\0\0\0".to_vec();
        bytes.extend([2, 0, 8, 34, 6, 34, 4, 8, 42, 24, 2]);
        let report = parse(Cursor::new(bytes)).unwrap();
        assert!(report.summary.contains("Match 42 · Radiant won"));
        assert!(report.deaths.is_empty());
    }

    #[test]
    fn rejects_other_files() {
        assert!(parse(Cursor::new([0; 32])).is_err());
        assert!(parse(Cursor::new(b"PBDEMS2\0\x10\0\0\0\0\0\0\0\x02\0\0")).is_err());
    }

    #[test]
    fn only_counts_real_hero_death_events() {
        let mut event = CMsgDotaCombatLogEntry::default();
        event.set_type(DotaCombatlogTypes::DotaCombatlogDeath);
        assert!(!hero_death(&event));
        event.is_target_hero = Some(true);
        assert!(hero_death(&event));
        event.is_target_illusion = Some(true);
        assert!(!hero_death(&event));
        event.is_target_illusion = Some(false);
        event.set_type(DotaCombatlogTypes::DotaCombatlogDamage);
        assert!(!hero_death(&event));
    }
}
