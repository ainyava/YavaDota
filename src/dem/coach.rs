use super::{Death, Report, time};
use crate::{GOLD, M, Settings, ai, builds, draft, eg, ui::persian};
use std::thread;

#[derive(Default)]
pub(super) struct Coach {
    notes: Option<Notes>,
    build_job: Option<thread::JoinHandle<Result<Vec<String>, String>>>,
    build: Option<Result<Vec<String>, String>>,
    pick: Option<(usize, usize)>,
    position: usize,
    moment: Option<usize>,
    question: String,
    reply: Option<Result<String, String>>,
    pending: Option<thread::JoinHandle<Result<String, String>>>,
}

fn event(d: &Death) -> String {
    format!("{} · {} → {}", time(d.seconds), d.attacker, d.victim)
}

struct Notes {
    items: Vec<String>,
    matchups: Vec<String>,
    rotation: String,
    decision: String,
    context: String,
}

fn analyze(
    r: &Report,
    (side, index): (usize, usize),
    position: usize,
    moment: Option<usize>,
) -> Notes {
    let hero = &r.teams[side][index];
    let allies: Vec<_> = r.teams[side]
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, n)| n.as_str())
        .collect();
    let enemies = &r.teams[1 - side];
    let role = if position >= 3 { "Support" } else { "Core" };
    let purchases: Vec<_> = r
        .purchases
        .iter()
        .filter(|p| p.hero == *hero)
        .map(|p| format!("{} {}", time(p.seconds), p.item))
        .collect();
    let mut matchups = vec![];
    for enemy in enemies {
        let deaths = r
            .deaths
            .iter()
            .filter(|d| d.victim == *hero && d.attacker == *enemy)
            .count();
        let mut tips = vec![];
        if let Some(reason) = draft::counter(hero, enemy) {
            tips.push(format!(
                "Respect their {reason}. Wait for them to commit before showing."
            ));
        }
        if let Some(reason) = draft::counter(enemy, hero) {
            tips.push(format!("Use your {reason} when an ally can follow up."));
        }
        if deaths > 0 {
            tips.push(format!(
                "Credited attacker on {deaths} of your deaths. Review how they reached you."
            ));
        }
        if !tips.is_empty() {
            matchups.push(format!("{enemy} · {}", tips.join(" ")));
        }
    }
    let focus = moment.map(|i| &r.deaths[i]);
    let mut items = vec![];
    for (i, (threat, names, _, _, _)) in draft::RULES.iter().enumerate() {
        let targets = enemies
            .iter()
            .filter(|n| names.split(", ").any(|h| h == n.as_str()))
            .map(String::as_str)
            .collect::<Vec<_>>();
        if !targets.is_empty() {
            let (core, support, _) = draft::DATA.items[i];
            let item = builds::name(if role == "Support" { support } else { core });
            let timing = r
                .purchases
                .iter()
                .find(|p| p.hero == *hero && p.item == item)
                .map(|p| {
                    let relative = match p.seconds.zip(focus.and_then(|d| d.seconds)) {
                        Some((buy, event)) if buy > event => {
                            format!(" · {} after this event", time(Some(buy - event)))
                        }
                        Some((buy, event)) if buy < event => {
                            format!(" · {} before this event", time(Some(event - buy)))
                        }
                        _ => String::new(),
                    };
                    format!(" · logged at {}{relative}", time(p.seconds))
                })
                .unwrap_or_default();
            items.push(format!(
                "{item} vs {} · {threat}{timing}",
                targets.join(", ")
            ));
        }
    }
    if items.is_empty() {
        for route in builds::routes(
            &Default::default(),
            &Default::default(),
            role,
            &allies.join(", "),
            &enemies.join(", "),
        )
        .into_iter()
        .filter(|route| route.title != "Standard")
        {
            items.push(format!(
                "{} options · {}",
                route.title,
                route.items.join(" / ")
            ));
        }
    }
    let rotation = [
        "Push the safe wave first. Join a nearby fight if it protects a tower or opens an objective, otherwise keep farming.",
        "Shove mid before rotating. Pair a rune with a side lane disable, then return before the next wave reaches your tower.",
        "Pressure the enemy carry’s tower. Once you have initiation, bring a support to invade behind your next wave.",
        "Leave when your offlaner can hold the wave. Move with mid through vision and return if the wave starts pushing away.",
        "Stabilize the carry’s wave before leaving. Ward the approach and keep a TP for a dive instead of walking across the map.",
    ][position].to_string();
    let mut nearby = vec![];
    let decision = if let Some(d) = focus {
        let mut lost = vec![];
        if let Some(t) = d.seconds {
            for other in &r.deaths {
                if let Some(s) = other.seconds
                    && t.abs_diff(s) <= 30
                {
                    nearby.push(event(other));
                    if s < t && r.teams[side].contains(&other.victim) {
                        lost.push(other.victim.as_str());
                    }
                }
            }
        }
        if !lost.is_empty() {
            format!(
                "{} died in the preceding 30s. Check who could still join before committing a TP. If outnumbered, trade a wave or defend the next tower.",
                lost.join(", ")
            )
        } else if d.victim == *hero {
            format!(
                "Rewind 15s before {}. Could you see {}? Identify an escape route before showing on the wave.",
                time(d.seconds),
                d.attacker
            )
        } else if enemies.contains(&d.victim) {
            format!(
                "After {} fell, check the nearest wave and enemy respawns. Can you take a tower instead of chasing?",
                d.victim
            )
        } else {
            format!(
                "Before {} fell, could a defensive TP have arrived safely? Compare the save with taking an objective elsewhere.",
                d.victim
            )
        }
    } else {
        "Check whether each move had a visible target, allied follow-up and a safe exit.".into()
    };
    let context = serde_json::json!({
        "mode":"Post-match replay. Times are combat log times. Purchases may be incomplete. No positions, visibility, cooldowns or inventory snapshots. Separate observations from hypotheses.",
        "hero":hero,"side":(["Radiant","Dire"][side]),"position":draft::POSITIONS[position].1,
        "allies":allies,"current_enemy_heroes":enemies,
        "purchases":purchases,"selected_event":focus.map(event),"events_within_30s":nearby,
        "personal_deaths":r.deaths.iter().filter(|d| d.victim == *hero).map(event).collect::<Vec<_>>(),
        "item_options":items,"matchups":matchups,"rotation_prompt":rotation,"decision_prompt":decision
    }).to_string();
    Notes {
        items,
        matchups,
        rotation,
        decision,
        context,
    }
}

impl Coach {
    pub(super) fn show(&mut self, u: &mut eg::Ui, r: &Report, settings: &Settings) {
        let previous = (self.pick, self.position, self.moment);
        u.horizontal_wrapped(|u| {
            eg::ComboBox::from_id_salt("replay hero")
                .selected_text(
                    self.pick
                        .map_or("Select my hero", |(s, i)| r.teams[s][i].as_str()),
                )
                .show_ui(u, |u| {
                    for (s, team) in r.teams.iter().enumerate() {
                        u.weak(["Radiant", "Dire"][s]);
                        for (i, name) in team.iter().enumerate() {
                            if u.selectable_value(&mut self.pick, Some((s, i)), name)
                                .changed()
                            {
                                self.position = draft::POSITIONS
                                    .iter()
                                    .position(|p| p.2.split('|').any(|h| h == name))
                                    .unwrap_or(0);
                                self.moment = r
                                    .deaths
                                    .iter()
                                    .position(|d| d.victim == *name || d.attacker == *name)
                                    .or_else(|| (!r.deaths.is_empty()).then_some(0));
                            }
                        }
                    }
                });
            if self.pick.is_some() {
                eg::ComboBox::from_id_salt("replay role")
                    .selected_text(draft::POSITIONS[self.position].1)
                    .show_ui(u, |u| {
                        for (i, (_, label, _)) in draft::POSITIONS.iter().enumerate() {
                            u.selectable_value(&mut self.position, i, *label);
                        }
                    });
            }
        });
        let Some(pick) = self.pick else { return };
        if let Some(i) = self.moment {
            eg::ComboBox::from_id_salt("decision")
                .selected_text(event(&r.deaths[i]))
                .show_ui(u, |u| {
                    for (j, d) in r.deaths.iter().enumerate() {
                        u.selectable_value(&mut self.moment, Some(j), event(d));
                    }
                });
        }
        if previous != (self.pick, self.position, self.moment) {
            if previous.0 != self.pick {
                self.build_job = None;
                self.build = None;
            }
            self.notes = None;
            self.reply = None;
            self.pending = None;
            self.question.clear();
        }
        let notes = self
            .notes
            .get_or_insert_with(|| analyze(r, pick, self.position, self.moment));
        u.colored_label(M, "DECISION & ROTATION");
        u.label(&notes.decision);
        u.label(&notes.rotation);
        u.colored_label(M, "ITEM OPTIONS & MATCHUPS");
        for line in notes.items.iter().chain(&notes.matchups) {
            u.label(line);
        }
        if self.build_job.as_ref().is_some_and(|job| job.is_finished()) {
            self.build = Some(
                self.build_job
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err("Build lookup failed".into())),
            );
        }
        let hero = &r.teams[pick.0][pick.1];
        if self.build_job.is_some() {
            u.spinner();
            u.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if u
            .button(format!("Load {hero} builds from OpenDota"))
            .clicked()
        {
            if let Some((id, _)) = builds::roster().into_iter().find(|(_, name)| name == hero) {
                self.build_job = Some(thread::spawn(move || builds::popular(id)));
            } else {
                self.build = Some(Err("Unknown hero ID".into()));
            }
        }
        match &self.build {
            Some(Ok(rows)) => {
                u.weak("Popular items by stage across roles · counts in parentheses");
                for row in rows {
                    u.label(row);
                }
            }
            Some(Err(e)) => {
                u.colored_label(GOLD, e);
            }
            None => (),
        }
        u.collapsing("Recorded purchases", |u| {
            let mut found = false;
            for p in r
                .purchases
                .iter()
                .filter(|p| p.hero == r.teams[pick.0][pick.1])
            {
                found = true;
                u.label(format!("{} · {}", time(p.seconds), p.item));
            }
            if !found {
                u.weak("No purchases recorded for this hero.");
            }
        });
        u.weak("Ask sends your question, lineups, role, purchases, death events and coaching notes to the provider in Settings.");
        u.add(
            eg::TextEdit::multiline(&mut self.question)
                .desired_rows(2)
                .hint_text("What could I have done differently here?"),
        );
        if self.pending.as_ref().is_some_and(|job| job.is_finished()) {
            self.reply = Some(
                self.pending
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err("Replay coach failed".into())),
            );
        }
        if self.pending.is_some() {
            u.spinner();
            u.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if u.button("Ask replay coach").clicked() {
            let q = match self.question.trim() {
                "" => "Review my item choices, matchups and rotation. Give one alternative decision at the selected event.",
                q => q,
            }.to_owned();
            let cfg = settings.clone();
            let context = notes.context.clone();
            self.reply = None;
            self.pending = Some(thread::spawn(move || ai::ask(context, q, cfg, |_, _| {})));
        }
        match &self.reply {
            Some(Ok(answer)) => {
                if !persian::show(u, answer) {
                    u.label(answer);
                }
            }
            Some(Err(e)) => {
                u.colored_label(GOLD, e);
            }
            None => (),
        }
        u.separator();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dem::Purchase;

    #[test]
    fn replay_advice_tracks_perspective_role_and_moment() {
        let death = |seconds, victim: &str, attacker: &str| Death {
            seconds: Some(seconds),
            victim: victim.into(),
            attacker: attacker.into(),
        };
        let report = Report {
            summary: "Match 123456".into(),
            teams: [
                vec!["Phantom Lancer".into()],
                vec!["Axe".into(), "Zeus".into()],
            ],
            purchases: vec![
                Purchase {
                    hero: "Axe".into(),
                    item: "Mjollnir".into(),
                    seconds: Some(130),
                },
                Purchase {
                    hero: "Axe".into(),
                    item: "Blink Dagger".into(),
                    seconds: Some(95),
                },
            ],
            deaths: vec![
                death(10, "Phantom Lancer", "Axe"),
                death(80, "Zeus", "Phantom Lancer"),
                death(100, "Axe", "Phantom Lancer"),
            ],
        };
        let axe = analyze(&report, (1, 0), 2, Some(2));
        assert!(axe.decision.contains("Zeus"));
        assert!(
            axe.items
                .iter()
                .any(|i| i.contains("Mjollnir") && i.contains("0:30 after"))
        );
        assert!(axe.matchups.iter().any(|m| m.contains("Phantom Lancer")));
        assert!(!axe.context.contains("123456"));
        let ctx: serde_json::Value = serde_json::from_str(&axe.context).unwrap();
        assert_eq!(ctx["side"], "Dire");
        assert_eq!(ctx["current_enemy_heroes"][0], "Phantom Lancer");
        assert_eq!(ctx["events_within_30s"].as_array().unwrap().len(), 2);
        assert_eq!(ctx["purchases"][1], "1:35 Blink Dagger");
        let support = analyze(&report, (1, 0), 3, Some(0));
        assert!(support.items.iter().any(|i| i.contains("Crimson Guard")));
        assert_ne!(support.rotation, axe.rotation);
        assert!(!support.decision.contains("Zeus"));
        let pl = analyze(&report, (0, 0), 0, Some(0));
        assert!(!pl.context.contains("1:35 Blink Dagger"));
        assert!(pl.decision.contains("Axe"));
    }

    #[test]
    fn missing_events_still_allow_role_advice() {
        let report = Report {
            teams: [vec!["Lion".into()], vec![]],
            ..Default::default()
        };
        let notes = analyze(&report, (0, 0), 4, None);
        assert!(!notes.items.is_empty());
        assert!(!notes.rotation.is_empty());
    }
}
