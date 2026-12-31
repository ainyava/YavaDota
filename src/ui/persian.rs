use crate::eg;

pub fn install(ctx: &eg::Context) {
    let paths = [
        "C:/Windows/Fonts/tahoma.ttf",
        "C:/Windows/Fonts/arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    if let Some(data) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
        let mut fonts = eg::FontDefinitions::default();
        fonts
            .font_data
            .insert("Persian".into(), eg::FontData::from_owned(data).into());
        fonts
            .families
            .entry(eg::FontFamily::Proportional)
            .or_default()
            .push("Persian".into());
        ctx.set_fonts(fonts)
    }
}
fn visual(line: &str) -> String {
    let shaped = ar_reshaper::reshape_line(line);
    let bidi = unicode_bidi::BidiInfo::new(&shaped, Some(unicode_bidi::Level::rtl()));
    bidi.paragraphs
        .iter()
        .map(|p| bidi.reorder_line(p, p.range.clone()))
        .collect()
}
// Wrap in logical order before applying bidi independently to each display line.
pub fn show(u: &mut eg::Ui, text: &str) -> bool {
    if !text.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) {
        return false;
    }
    let font = eg::TextStyle::Body.resolve(u.style());
    u.with_layout(eg::Layout::top_down(eg::Align::RIGHT), |u| {
        for para in text.lines() {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let candidate = format!("{line} {word}");
                if !line.is_empty()
                    && u.painter()
                        .layout_no_wrap(candidate.clone(), font.clone(), crate::C::WHITE)
                        .size()
                        .x
                        > u.available_width()
                {
                    u.label(visual(&line));
                    line = word.into();
                } else {
                    line = candidate.trim_start().into()
                }
            }
            u.label(visual(&line));
        }
    });
    true
}
#[test]
fn mixed_script_preserves_names() {
    let line = visual("بعد از Blink Dagger حرکت کن");
    assert!(line.contains("Blink Dagger"));
    assert!(line.chars().any(|c| c as u32 > 0xfb00));
}
