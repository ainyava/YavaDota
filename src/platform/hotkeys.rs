use crate::{Msg, Sender};
use std::error::Error;

// Sample key state without registering shortcuts or taking keyboard focus.
pub fn keys(tx: &Sender<Msg>) -> Result<(), Box<dyn Error>> {
    #[cfg(windows)]
    let sample = || -> Result<_, Box<dyn Error>> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let down = |key| unsafe { GetAsyncKeyState(key as i32) < 0 };
        Ok((
            [VK_F7, VK_F8, VK_F9, VK_F10].map(down),
            [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .into_iter()
                .any(down),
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
        let mut codes = [0usize; 4];
        let mut modifiers = Vec::new();
        for (i, row) in m.keysyms.chunks(m.keysyms_per_keycode as usize).enumerate() {
            let code = usize::from(s.min_keycode) + i;
            match row[0] {
                key @ 0xffc4..=0xffc7 => codes[(key - 0xffc4) as usize] = code,
                0xffe1..=0xffe4 | 0xffe7..=0xffec | 0xfe03 => modifiers.push(code),
                _ => {}
            }
        }
        move || -> Result<_, Box<dyn Error>> {
            let state = c.query_keymap()?.reply()?.keys;
            let down = |k: usize| k != 0 && state[k / 8] & (1 << (k % 8)) != 0;
            Ok((codes.map(down), modifiers.iter().copied().any(down)))
        }
    };
    let mut previous = [false; 4];
    loop {
        let (held, modified) = sample()?;
        changes(previous, held, modified, |msg| tx.send(msg))?;
        previous = held;
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
}

fn changes<E>(
    previous: [bool; 4],
    held: [bool; 4],
    modified: bool,
    mut send: impl FnMut(Msg) -> Result<(), E>,
) -> Result<(), E> {
    if held[0] != previous[0] {
        send(Msg::Talk(held[0]))?;
    }
    for i in 1..4 {
        if held[i] && !previous[i] && !modified {
            send(Msg::Key(i as u32 - 1))?;
        }
    }
    Ok(())
}

#[test]
fn shortcuts_fire_once_and_ignore_modified_presses() {
    let mut previous = [false; 4];
    let mut events = Vec::new();
    for (held, modified) in [
        ([false, true, false, false], true),
        ([false, true, false, false], false),
        ([false; 4], false),
        ([true, true, false, false], false),
        ([true, true, false, false], false),
        ([false; 4], true),
    ] {
        changes(previous, held, modified, |msg| {
            events.push(msg);
            Ok::<_, ()>(())
        })
        .unwrap();
        previous = held;
    }
    assert!(matches!(
        events.as_slice(),
        [Msg::Talk(true), Msg::Key(0), Msg::Talk(false)]
    ));
}
