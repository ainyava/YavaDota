use crate::{Msg, Sender};
#[cfg(not(windows))]
use x11rb::{connection::Connection, protocol::xproto::*};
#[cfg(not(windows))]
pub fn keys(tx: &Sender<Msg>) -> Result<(), Box<dyn std::error::Error>> {
    let (c, i) = x11rb::connect(None)?;
    let s = c.setup();
    let m = c
        .get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1)?
        .reply()?;
    let mut codes = vec![];
    for (n, row) in m.keysyms.chunks(m.keysyms_per_keycode as usize).enumerate() {
        if (0xffc5..=0xffc7).contains(&row[0]) {
            let k = s.min_keycode + n as u8;
            for mask in [0u16, 2, 16, 18] {
                c.grab_key(
                    false,
                    s.roots[i].root,
                    mask.into(),
                    k,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )?
                .check()?;
            }
            codes.push((k, row[0] - 0xffc5));
        }
    }
    loop {
        if let x11rb::protocol::Event::KeyPress(e) = c.wait_for_event()?
            && let Some((_, key)) = codes.iter().find(|x| x.0 == e.detail)
        {
            tx.send(Msg::Key(*key))?;
        }
    }
}
#[cfg(windows)]
pub fn keys(tx: &Sender<Msg>) -> Result<(), Box<dyn std::error::Error>> {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, VK_F8},
        WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
    };
    let hwnd = std::ptr::null_mut();
    // Thread-owned registrations are released when this worker exits.
    for id in 0..3 {
        if unsafe { RegisterHotKey(hwnd, id, MOD_NOREPEAT, VK_F8 as u32 + id as u32) } == 0 {
            return Err(format!(
                "F{} unavailable: {}",
                8 + id,
                std::io::Error::last_os_error()
            )
            .into());
        }
    }
    // MSG is plain Win32 data. GetMessageW writes it on this thread.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        match unsafe { GetMessageW(&mut msg, hwnd, 0, 0) } {
            -1 => return Err(std::io::Error::last_os_error().into()),
            0 => return Ok(()),
            _ if msg.message == WM_HOTKEY => tx.send(Msg::Key(msg.wParam as u32))?,
            _ => {}
        }
    }
}

// Observe only the configured push-to-talk key. No input is synthesized.
pub fn ptt(tx: Sender<Msg>) {
    #[cfg(not(windows))]
    let held = {
        let Ok((c, _)) = x11rb::connect(None) else {
            return;
        };
        let s = c.setup();
        let Some(m) = c
            .get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1)
            .ok()
            .and_then(|r| r.reply().ok())
        else {
            return;
        };
        let Some(i) = m
            .keysyms
            .chunks(m.keysyms_per_keycode as usize)
            .position(|k| k[0] == 0xffc4)
        else {
            return;
        };
        let k = i + s.min_keycode as usize;
        move || {
            c.query_keymap()
                .ok()
                .and_then(|r| r.reply().ok())
                .is_some_and(|v| v.keys[k / 8] & (1 << (k % 8)) != 0)
        }
    };
    #[cfg(windows)]
    let held =
        || unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x76) < 0 };
    let mut before = false;
    loop {
        let now = held();
        if now != before && tx.send(Msg::Talk(now)).is_err() {
            break;
        }
        before = now;
        std::thread::sleep(std::time::Duration::from_millis(35));
    }
}
