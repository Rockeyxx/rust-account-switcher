//! The window of another program: what Narrator reads there, and the keys that the user presses.

use std::time::{Duration, Instant};

use raswitcher_core::os::{Hive, Key, Registry, windows::Windows};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        },
        UI::{
            Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants},
            Input::KeyboardAndMouse::{
                MAPVK_VK_TO_VSC, MapVirtualKeyW, VIRTUAL_KEY, VK_DOWN, VK_RETURN, VK_TAB,
            },
            WindowsAndMessaging::{
                EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
                PostMessageW, WM_CLOSE, WM_KEYDOWN, WM_KEYUP,
            },
        },
    },
    core::BOOL,
};

pub const DOWN: VIRTUAL_KEY = VK_DOWN;
pub const ENTER: VIRTUAL_KEY = VK_RETURN;
pub const TAB: VIRTUAL_KEY = VK_TAB;

/// Wine cannot say what is inside a window.
fn on_wine() -> bool {
    let key = Key::new(Hive::CurrentUser, r"Software\Wine");
    Windows.values(&key).unwrap().is_some()
}

/// Waits until Narrator finds something with each of these names in the window.
pub fn shows(window: HWND, wanted: &[&str]) {
    if on_wine() {
        return;
    }
    let mut names = vec![];
    let complete = within(Duration::from_secs(10), || {
        names = names_in(window).unwrap_or_default();
        wanted
            .iter()
            .all(|wanted| names.iter().any(|name| name == wanted))
    });
    assert!(complete, "{names:?}");
}

fn names_in(window: HWND) -> windows::core::Result<Vec<String>> {
    // SAFETY: COM is started before it is used, and a window that is gone gives an error.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let window = automation.ElementFromHandle(window)?;
        let all = window.FindAll(TreeScope_Descendants, &automation.CreateTrueCondition()?)?;
        let mut names = vec![];
        for number in 0..all.Length()? {
            let name = all.GetElement(number)?.CurrentName()?;
            names.push(String::from_utf16_lossy(&name));
        }
        Ok(names)
    }
}

/// The visible window of this program.
pub fn window_of(process: u32) -> Option<HWND> {
    struct Wanted {
        process: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn look(window: HWND, wanted: LPARAM) -> BOOL {
        // SAFETY: `EnumWindows` passes on the address from below, which lives until it returns.
        unsafe {
            let wanted = &mut *(wanted.0 as *mut Wanted);
            let (mut process, mut title) = (0, [0; 100]);
            GetWindowThreadProcessId(window, Some(&mut process));
            let length = GetWindowTextW(window, &mut title) as usize;
            if process == wanted.process
                && IsWindowVisible(window).as_bool()
                && String::from_utf16_lossy(&title[..length]) == raswitcher_core::APP_NAME
            {
                wanted.found = Some(window);
            }
        }
        true.into()
    }
    let mut wanted = Wanted {
        process,
        found: None,
    };
    // SAFETY: as above.
    unsafe { EnumWindows(Some(look), LPARAM(&raw mut wanted as isize)) }.unwrap();
    wanted.found
}

pub fn close(window: HWND) {
    post(window, WM_CLOSE, 0, 0);
}

pub fn key(window: HWND, key: VIRTUAL_KEY) {
    // SAFETY: this only looks a number up.
    let place = unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) } << 16;
    post(window, WM_KEYDOWN, key.0.into(), place | 1);
    post(window, WM_KEYUP, key.0.into(), place | 0xC000_0001);
}

fn post(window: HWND, message: u32, what: usize, about: u32) {
    let about = LPARAM(about as i32 as isize);
    // SAFETY: none of these messages has an address in it.
    unsafe { PostMessageW(Some(window), message, WPARAM(what), about) }.unwrap();
}

pub fn within(limit: Duration, mut reached: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    loop {
        if reached() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
