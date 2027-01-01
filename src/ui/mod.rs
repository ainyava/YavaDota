mod hero_picker;
pub mod icons;
pub mod overlay;
pub mod panels;
pub mod persian;
pub mod review;

use crate::{C, eg};

pub fn overlay_visuals(alpha: u8) -> eg::Visuals {
    // Always derive colors from the original palette so repeated frames don't fade.
    let mut v = eg::Visuals::dark();
    v.override_text_color = Some(C::from_rgb(223, 234, 242));
    v.widgets.inactive.weak_bg_fill = C::from_rgb(33, 47, 64);
    v.selection.bg_fill = C::from_rgb(23, 103, 95).gamma_multiply_u8(alpha);
    v.window_fill = v.window_fill.gamma_multiply_u8(alpha);
    v.panel_fill = v.panel_fill.gamma_multiply_u8(alpha);

    // Controls are painted over the panel. Keep their extra tint light so
    // stacking the two backgrounds doesn't obscure the game.
    let tint = |color: C| color.gamma_multiply_u8(alpha / 2);
    v.extreme_bg_color = tint(C::from_rgb(4, 10, 18));
    v.faint_bg_color = tint(v.faint_bg_color);
    v.code_bg_color = tint(v.code_bg_color);
    let widgets = &mut v.widgets;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.bg_fill = tint(state.bg_fill);
        state.weak_bg_fill = tint(state.weak_bg_fill);
    }
    v
}

#[test]
fn opacity_scales_control_backgrounds_only() {
    let backgrounds = |v: &eg::Visuals| {
        let w = &v.widgets;
        [
            v.extreme_bg_color,
            v.selection.bg_fill,
            v.window_fill,
            w.inactive.weak_bg_fill,
            w.hovered.bg_fill,
            w.active.bg_fill,
            w.open.bg_fill,
        ]
    };
    let clear = overlay_visuals(0);
    let low = overlay_visuals(80);
    let high = overlay_visuals(220);
    assert!(backgrounds(&clear).iter().all(|c| c.a() == 0));
    for (a, b) in backgrounds(&low).into_iter().zip(backgrounds(&high)) {
        assert!(a.a() > 0 && a.a() < b.a());
    }
    assert_eq!(low.text_color(), high.text_color());
    assert_eq!(low.widgets.active.fg_stroke, high.widgets.active.fg_stroke);
}
