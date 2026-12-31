use crate::{Msg, Sender, eg};
use serde::{Deserialize, Serialize};
use std::{error::Error, sync::mpsc::Receiver};

const KEYS: [&str; 48] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "A", "B", "C", "D",
    "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W",
    "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
];
const MODS: [&str; 4] = ["None", "Ctrl", "Shift", "Alt"];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Binding {
    key: u8,
    modifier: u8,
}
impl std::fmt::Display for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.modifier != 0 {
            write!(f, "{}+", MODS[self.modifier as usize])?;
        }
        f.write_str(KEYS[self.key as usize])
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Bindings(pub [Binding; 4]);
impl Default for Bindings {
    fn default() -> Self {
        Self([6, 7, 8, 9].map(|key| Binding { key, modifier: 0 }))
    }
}
impl Bindings {
    pub fn valid(&self) -> bool {
        self.0.iter().enumerate().all(|(i, b)| {
            usize::from(b.key) < KEYS.len()
                && usize::from(b.modifier) < MODS.len()
                && !self.0[..i].contains(b)
        })
    }
    fn assign(&mut self, i: usize, b: Binding) {
        if let Some(other) = self.0.iter().position(|k| *k == b) {
            self.0.swap(i, other);
        } else {
            self.0[i] = b;
        }
    }
    pub fn ui(&mut self, u: &mut eg::Ui) {
        u.horizontal(|u| {
            u.colored_label(crate::M, "HOTKEYS");
            if u.button("Reset hotkeys").clicked() {
                *self = Self::default();
            }
        });
        eg::Grid::new("hotkey settings").show(u, |u| {
            for (i, name) in ["Hold to talk", "Menu / HUD", "Hide / show", "Quit"]
                .iter()
                .enumerate()
            {
                u.label(*name);
                let mut b = self.0[i];
                for (id, value, options) in [
                    ("mod", &mut b.modifier, MODS.as_slice()),
                    ("key", &mut b.key, KEYS.as_slice()),
                ] {
                    let mut selected = *value as usize;
                    eg::ComboBox::from_id_salt((id, i)).width(75.).show_index(
                        u,
                        &mut selected,
                        options.len(),
                        |j| options[j],
                    );
                    *value = selected as u8;
                }
                self.assign(i, b);
                u.end_row();
            }
        });
        u.small("Changes apply immediately. Choosing a used shortcut swaps the two actions.");
        u.small("Global shortcuts also fire while typing. Save settings to keep changes.");
    }
}

// Observe only the configured keys. Never register or consume shortcuts.
pub fn keys(
    tx: &Sender<Msg>,
    mut bindings: Bindings,
    updates: Receiver<Bindings>,
) -> Result<(), Box<dyn Error>> {
    #[cfg(windows)]
    let sample = |bindings: Bindings| -> Result<_, Box<dyn Error>> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let down = |key| unsafe { GetAsyncKeyState(key as i32) < 0 };
        let held = bindings.0.map(|b| {
            down(match b.key {
                0..=11 => VK_F1 + u16::from(b.key),
                _ => u16::from(KEYS[b.key as usize].as_bytes()[0]),
            })
        });
        Ok((
            held,
            [
                down(VK_CONTROL),
                down(VK_SHIFT),
                down(VK_MENU),
                down(VK_LWIN) || down(VK_RWIN),
            ],
        ))
    };
    #[cfg(not(windows))]
    let sample = {
        use x11rb::{connection::Connection, protocol::xproto::*};
        let (c, _) = x11rb::connect(None)?;
        let s = c.setup();
        let m = c
            .get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1)?
            .reply()?;
        let mut codes = [0usize; KEYS.len()];
        let mut modifiers = Vec::new();
        for (i, row) in m.keysyms.chunks(m.keysyms_per_keycode as usize).enumerate() {
            let code = usize::from(s.min_keycode) + i;
            match row[0] {
                key @ 0xffbe..=0xffc9 => codes[(key - 0xffbe) as usize] = code,
                key @ 97..=122 => codes[12 + (key - 97) as usize] = code,
                key @ 48..=57 => codes[38 + (key - 48) as usize] = code,
                0xffe3 | 0xffe4 => modifiers.push((code, 0)),
                0xffe1 | 0xffe2 => modifiers.push((code, 1)),
                0xffe9 | 0xffea => modifiers.push((code, 2)),
                0xffe7 | 0xffe8 | 0xffeb | 0xffec | 0xfe03 => modifiers.push((code, 3)),
                _ => {}
            }
        }
        move |bindings: Bindings| -> Result<_, Box<dyn Error>> {
            let state = c.query_keymap()?.reply()?.keys;
            let down = |k: usize| k != 0 && state[k / 8] & (1 << (k % 8)) != 0;
            let mut mods = [false; 4];
            for &(code, index) in &modifiers {
                mods[index] |= down(code);
            }
            Ok((bindings.0.map(|b| down(codes[b.key as usize])), mods))
        }
    };
    let mut previous = [false; 4];
    let mut talking = false;
    loop {
        if let Some(next) = updates.try_iter().last() {
            if talking {
                tx.send(Msg::Talk(false))?;
                talking = false;
            }
            bindings = next;
            previous = sample(bindings)?.0;
        }
        let (held, mods) = sample(bindings)?;
        changes(tx, bindings, previous, held, mods, &mut talking)?;
        previous = held;
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
}
impl Binding {
    fn matches(self, mods: [bool; 4]) -> bool {
        mods == std::array::from_fn(|i| self.modifier as usize == i + 1)
    }
}

fn changes(
    tx: &Sender<Msg>,
    bindings: Bindings,
    previous: [bool; 4],
    held: [bool; 4],
    mods: [bool; 4],
    talking: &mut bool,
) -> Result<(), std::sync::mpsc::SendError<Msg>> {
    if *talking && (!held[0] || !bindings.0[0].matches(mods)) {
        tx.send(Msg::Talk(false))?;
        *talking = false;
    }
    for i in 0..4 {
        if held[i] && !previous[i] && bindings.0[i].matches(mods) {
            if i == 0 {
                *talking = true;
                tx.send(Msg::Talk(true))?;
            } else {
                tx.send(Msg::Key(i as u32 - 1))?;
            }
        }
    }
    Ok(())
}

#[test]
fn shortcuts_fire_once_and_ignore_modified_presses() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut previous = [false; 4];
    let mut talking = false;
    for (held, ctrl) in [
        ([false, true, false, false], true),
        ([false, true, false, false], false),
        ([false; 4], false),
        ([true, true, false, false], false),
        ([true, true, false, false], false),
        ([false; 4], true),
    ] {
        changes(
            &tx,
            Bindings::default(),
            previous,
            held,
            [ctrl, false, false, false],
            &mut talking,
        )
        .unwrap();
        previous = held;
    }
    assert!(matches!(
        rx.try_iter().collect::<Vec<_>>().as_slice(),
        [Msg::Talk(true), Msg::Key(0), Msg::Talk(false)]
    ));
}

#[test]
fn custom_shortcuts_swap_and_persist() {
    let mut settings = crate::Settings::default();
    let bindings = &mut settings.hotkeys;
    bindings.assign(1, bindings.0[2]);
    assert_eq!(bindings.0[2].to_string(), "F8");
    bindings.assign(
        3,
        Binding {
            key: 28,
            modifier: 1,
        },
    );
    assert_eq!(bindings.0[3].to_string(), "Ctrl+Q");
    assert!(bindings.valid());
    let saved: crate::Settings =
        serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(saved.hotkeys, settings.hotkeys);
    let (tx, rx) = std::sync::mpsc::channel();
    changes(
        &tx,
        saved.hotkeys,
        [false; 4],
        [false, false, false, true],
        [true, false, false, false],
        &mut false,
    )
    .unwrap();
    assert!(matches!(rx.try_recv(), Ok(Msg::Key(2))));
}
