use crate::*;

#[derive(Default)]
pub struct Conversation {
    pub turns: std::collections::VecDeque<(String, String)>,
    pub pending: String,
    pub last: String,
    pub started: Option<Instant>,
    pub latency: Option<Duration>,
    pub recording: bool,
}
impl App {
    pub fn ask(&mut self, context: String, q: String) {
        self.chat.pending = q.clone();
        self.chat.started = Some(Instant::now());
        let mut cfg = self.settings.clone();
        if self.state["hero"]["alive"] == false {
            cfg.words = cfg.words.saturating_mul(2).min(160)
        } else if self.analysis.fight {
            cfg.words = 15
        }
        self.busy = true;
        ai::start(self.tx.clone(), self.epoch, context, q, cfg);
    }
    pub fn command(&mut self, c: &eg::Context) -> Option<String> {
        let cmd = self
            .q
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        let t = self
            .game
            .clock
            .filter(|t| *t >= 0 && self.last.is_some_and(|x| x.elapsed().as_secs() < 15));
        let answer = match cmd.as_str() {
            "show draft" => {
                self.tab = 0;
                self.set_overlay(c, Overlay::Menu);
                "Draft open".into()
            }
            "hide overlay" => {
                self.set_overlay(c, Overlay::Hidden);
                String::new()
            }
            "stop talking" => {
                self.audio.silence();
                String::new()
            }
            "repeat that" => self.chat.last.clone(),
            "read my last death" => self
                .analysis
                .review
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(". "),
            "when is the next rune" | "when's the next rune" => t
                .map(|x| {
                    format!(
                        "River in {} seconds. Bounty in {} seconds.",
                        120 - x % 120,
                        180 - x % 180
                    )
                })
                .unwrap_or("Waiting for live clock".into()),
            "mark roshan dead" | "mark rosh dead" => {
                if let Some(x) = t {
                    if self.game.killed.is_none_or(|k| x - k > 60) {
                        self.game.killed = Some(x);
                        self.game.deaths += 1;
                    }
                    "Roshan marked".into()
                } else {
                    "Waiting for live clock".into()
                }
            }
            "how much gold until blink" | "how much gold until blink dagger" => {
                if t.is_some()
                    && let Some(g) = self.state["player"]["gold"].as_i64()
                {
                    let gap = builds::CATALOG["blink"][1].as_i64()?
                        - g
                        - builds::credit("blink", &mut builds::owned(&self.state));
                    format!("{} gold until Blink Dagger", gap.max(0))
                } else {
                    "Waiting for live gold".into()
                }
            }
            _ => return None,
        };
        self.answer_time = Some(Instant::now());
        if !answer.is_empty() {
            self.chat.last = answer.clone();
            if self.settings.speak {
                self.audio.say(&self.settings, &answer)
            }
        }
        Some(answer)
    }
}
