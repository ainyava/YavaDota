use std::collections::{HashMap, VecDeque};
#[derive(Default)]
pub struct Notices {
    pub log: VecDeque<(i64, u8, String)>,
    last: HashMap<&'static str, i64>,
}
impl Notices {
    pub fn push(&mut self, t: i64, level: u8, key: &'static str, text: String) {
        if self
            .last
            .get(key)
            .is_some_and(|p| t - p < if level == 3 { 8 } else { 25 })
        {
            return;
        }
        self.last.insert(key, t);
        self.log.push_front((t, level, text));
        self.log.truncate(20)
    }
    pub fn current(&self, t: i64, fight: bool) -> Option<&str> {
        self.log
            .iter()
            .filter(|(at, p, _)| (0..8).contains(&(t - at)) && (!fight || *p >= 3))
            .max_by_key(|(at, p, _)| (*p, *at))
            .map(|(_, _, s)| s.as_str())
    }
}
#[test]
fn priority_and_cooldown() {
    let mut n = Notices::default();
    n.push(31, 1, "farm", "farm".into());
    n.push(32, 1, "farm", "again".into());
    assert_eq!(n.log.len(), 1);
    assert_eq!(n.current(33, true), None);
    n.push(33, 3, "health", "low".into());
    assert_eq!(n.current(34, true), Some("low"));
    assert_eq!(n.current(43, false), None)
}
