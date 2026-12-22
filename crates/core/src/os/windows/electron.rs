//! Closes Discord and Spotify. They save their login only when they are closed with Alt+F4.
//!
//! The keys go to the window that is in front, whatever it is. So the app sends them only while a
//! window of the launcher is there, and it never connects its own input to another window, which
//! could be a game.

use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_F4, VK_LMENU, VK_MENU, VK_RMENU,
};
use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use super::Windows;
use super::process::{Family, ask_to_close, program_of};
use crate::error::Result;
use crate::os::{Programs, Start};

/// Until the window is in front.
const OPENING: Duration = Duration::from_secs(20);
/// The window takes no keys before that.
const SETTLING: Duration = Duration::from_millis(450);
const TRIES: u32 = 12;
const BETWEEN_TRIES: Duration = Duration::from_millis(50);
/// Discord needs up to 26 seconds to save its data.
const CLOSING: Duration = Duration::from_secs(35);

/// Whether all programs have ended.
pub(super) fn close(family: &mut Family<'_>, open: &Start) -> Result<bool> {
    let earlier = in_front();
    // This opens the window, also if there is only the icon next to the clock.
    if Windows.start(open).is_ok() && comes_to_the_front(family)? {
        std::thread::sleep(SETTLING);
        send_keys(family);
        if let Some(earlier) = earlier {
            // SAFETY: Windows checks whether the window still exists, and may refuse.
            let _ = unsafe { SetForegroundWindow(earlier) };
        }
    }
    ask_to_close(&family.running());
    family.wait(CLOSING)
}

fn in_front() -> Option<HWND> {
    // SAFETY: the function takes nothing. For a moment there can be no such window.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then_some(window)
}

fn is_in_front(family: &Family<'_>) -> bool {
    let program = in_front().and_then(program_of);
    program.is_some_and(|program| family.launcher().contains(&program))
}

/// Ends early if all programs have ended.
fn comes_to_the_front(family: &mut Family<'_>) -> Result<bool> {
    let end = Instant::now() + OPENING;
    while Instant::now() < end {
        family.update()?;
        if is_in_front(family) {
            return Ok(true);
        }
        if family.running().is_empty() {
            return Ok(false);
        }
        std::thread::sleep(BETWEEN_TRIES);
    }
    Ok(false)
}

fn send_keys(family: &Family<'_>) {
    for _ in 0..TRIES {
        // Twice, because the window can lose its place at any moment.
        if is_in_front(family) && is_in_front(family) {
            release();
            send(&[
                (VK_MENU, KEYBD_EVENT_FLAGS(0)),
                (VK_F4, KEYBD_EVENT_FLAGS(0)),
                (VK_F4, KEYEVENTF_KEYUP),
                (VK_MENU, KEYEVENTF_KEYUP),
            ]);
            release();
            return;
        }
        std::thread::sleep(BETWEEN_TRIES);
    }
}

/// So that no key stays pressed, whatever happened before.
fn release() {
    send(&[VK_MENU, VK_LMENU, VK_RMENU, VK_F4].map(|key| (key, KEYEVENTF_KEYUP)));
}

fn send(keys: &[(VIRTUAL_KEY, KEYBD_EVENT_FLAGS)]) {
    let input = |&(key, flags): &(VIRTUAL_KEY, KEYBD_EVENT_FLAGS)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs: Vec<INPUT> = keys.iter().map(input).collect();
    // SAFETY: the function reads the list, whose entries have the size that it is told. If Windows
    // refuses the keys, the close message follows anyway.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}
