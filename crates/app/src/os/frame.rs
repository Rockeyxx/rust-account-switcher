use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{COLORREF, HWND},
    Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    },
    UI::WindowsAndMessaging::SetForegroundWindow,
};

/// Asks Windows 11 for round corners. Says no on Windows 10, which has none.
pub fn round_corners(window: &slint::Window) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    let round = set(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    if round {
        // The window draws its own border.
        set(window, DWMWA_BORDER_COLOR, COLORREF(DWMWA_COLOR_NONE));
    }
    round
}

/// Brings the window above all others. Windows allows it if the user has just started a copy of the
/// app or clicked on its icon.
pub fn to_front(window: &slint::Window) {
    if let Some(window) = handle(window) {
        // SAFETY: Windows checks the number of the window itself.
        let _ = unsafe { SetForegroundWindow(window) };
    }
}

fn handle(window: &slint::Window) -> Option<HWND> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

fn set<T>(window: HWND, attribute: DWMWINDOWATTRIBUTE, value: T) -> bool {
    let size = size_of::<T>() as u32;
    // SAFETY: Windows only reads `size` bytes from `value` during the call.
    unsafe { DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), size) }.is_ok()
}
