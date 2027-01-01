use crate::{builds, eg};
use eg::{Key, Modifiers, Ui};

#[derive(Clone, Default)]
struct Search {
    query: String,
    cursor: usize,
}

fn matches<'a>(
    names: impl Iterator<Item = &'a str>,
    selected: &[String],
    query: &str,
) -> Vec<&'a str> {
    let q = query.trim().to_lowercase();
    let mut hits: Vec<_> = names
        .filter(|name| {
            name.to_lowercase().contains(&q)
                && !selected.iter().any(|s| s.eq_ignore_ascii_case(name))
        })
        .collect();
    hits.sort_by_key(|name| {
        (
            !name.eq_ignore_ascii_case(&q),
            !name.to_lowercase().starts_with(&q),
        )
    });
    hits
}

pub fn roster() -> Vec<&'static str> {
    builds::roster().into_iter().map(|(_, name)| name).collect()
}

pub fn field(u: &mut Ui, key: &str, value: &mut String, single: bool, names: &[&str]) -> bool {
    let mut selected = value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if picker(u, key, &mut selected, single, names) {
        *value = selected.join(", ");
        return true;
    }
    false
}

pub fn picker(
    u: &mut Ui,
    key: impl std::hash::Hash,
    selected: &mut Vec<String>,
    single: bool,
    names: &[&str],
) -> bool {
    let id = u.make_persistent_id(key);
    let mut state = u.data_mut(|d| d.get_temp::<Search>(id)).unwrap_or_default();
    let focused = u.memory(|m| m.has_focus(id));
    let pressed = |key| focused && u.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let mut changed = false;
    if state.query.is_empty() && pressed(Key::Backspace) {
        changed = selected.pop().is_some();
    }
    if pressed(Key::Escape) {
        state = Search::default();
    }
    let searching = !state.query.trim().is_empty();
    let enter = searching && pressed(Key::Enter);
    let down = searching && pressed(Key::ArrowDown);
    let up = searching && pressed(Key::ArrowUp);
    let mut pick = None;
    u.push_id(id, |u| {
        u.horizontal_wrapped(|u| {
            selected.retain(|name| {
                let remove = u
                    .add(
                        eg::Button::new(format!("{name}  ×"))
                            .selected(true)
                            .corner_radius(10.),
                    )
                    .on_hover_text("Remove hero")
                    .clicked();
                changed |= remove;
                !remove
            });
            let edit = u.add(
                eg::TextEdit::singleline(&mut state.query)
                    .id(id)
                    .desired_width(135.)
                    .hint_text(if single { "Choose hero" } else { "Add hero" }),
            );
            if edit.changed() {
                state.cursor = 0;
            }
            eg::ComboBox::from_id_salt("browse")
                .width(66.)
                .selected_text("Browse")
                .show_ui(u, |u| {
                    for name in matches(names.iter().copied(), selected, "") {
                        if u.selectable_label(false, name).clicked() {
                            pick = Some(name);
                        }
                    }
                });
        });
        if !state.query.trim().is_empty() {
            let hits = matches(names.iter().copied(), selected, &state.query);
            if hits.is_empty() {
                u.weak("No matching heroes");
                return;
            }
            state.cursor = (state.cursor + usize::from(down))
                .saturating_sub(usize::from(up))
                .min(hits.len() - 1);
            if enter {
                pick = Some(hits[state.cursor]);
            }
            u.horizontal_wrapped(|u| {
                for (i, &name) in hits.iter().enumerate().skip(state.cursor / 6 * 6).take(6) {
                    if u.selectable_label(i == state.cursor, name).clicked() {
                        pick = Some(name);
                    }
                }
            });
        }
    });
    if let Some(name) = pick {
        if single {
            selected.clear();
        }
        selected.push(name.to_owned());
        state = Search::default();
        changed = true;
    }
    if changed {
        u.memory_mut(|m| m.request_focus(id));
    }
    u.data_mut(|d| d.insert_temp(id, state));
    changed
}

#[test]
fn suggestions_prioritize_prefixes_and_skip_selected_heroes() {
    let names = ["Crystal Maiden", "Anti-Mage", "Magnus", "Mars"];
    assert_eq!(
        matches(names.into_iter(), &["MARS".into()], " Ma "),
        ["Magnus", "Crystal Maiden", "Anti-Mage"]
    );
}

#[test]
fn keyboard_selects_and_removes_only_after_query_is_empty() {
    let ctx = eg::Context::default();
    let mut value = String::from("Axe");
    let mut frame = |event: Option<eg::Event>| {
        let input = eg::RawInput {
            events: event.into_iter().collect(),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            eg::CentralPanel::default().show(ctx, |u| {
                let id = u.make_persistent_id("team");
                u.memory_mut(|m| m.request_focus(id));
                field(u, "team", &mut value, false, &["Axe", "Lina", "Lion"]);
            });
        });
        value.clone()
    };
    let key = |key| {
        Some(eg::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        })
    };
    frame(None);
    frame(Some(eg::Event::Text("li".into())));
    frame(key(Key::ArrowDown));
    assert_eq!(frame(key(Key::Enter)), "Axe, Lion");
    frame(Some(eg::Event::Text("a".into())));
    assert_eq!(frame(key(Key::Backspace)), "Axe, Lion");
    assert_eq!(frame(key(Key::Backspace)), "Axe");
}
