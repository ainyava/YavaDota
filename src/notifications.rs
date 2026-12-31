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

// UpdateLayeredWindow expects premultiplied BGRA. Only the glyphs and
// their one-pixel black outline receive nonzero opacity.
#[cfg(any(windows, test))]
pub fn apply_alpha(pixels: &mut [u32], width: usize, first_end: usize) {
    let mask: Vec<_> = pixels.iter().map(|p| p & 255).collect();
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let coverage = mask[i];
        let mut alpha = coverage;
        if i % width > 0 {
            alpha = alpha.max(mask[i - 1]);
        }
        if i % width + 1 < width {
            alpha = alpha.max(mask[i + 1]);
        }
        if i >= width {
            alpha = alpha.max(mask[i - width]);
        }
        if i + width < mask.len() {
            alpha = alpha.max(mask[i + width]);
        }
        let [r, g, b, _] = if i / width < first_end {
            crate::GOLD
        } else {
            crate::C::WHITE
        }
        .to_array();
        let scale = |c: u8| u32::from(c) * coverage / 255;
        *pixel = (alpha << 24) | (scale(r) << 16) | (scale(g) << 8) | scale(b);
    }
}

#[test]
fn empty_pixels_are_transparent() {
    let mut pixels = [0xff000000; 25];
    pixels[7] = 0xffffff;
    pixels[20] = 128;
    apply_alpha(&mut pixels, 5, 3);
    assert_eq!(pixels[7], 0xffffbf6e);
    assert_eq!(pixels[6], 0xff000000);
    assert_eq!(pixels[20], 0x80808080);
    assert_eq!(pixels[19], 0);
    assert_eq!(pixels.iter().filter(|&&p| p != 0).count(), 8);
}
