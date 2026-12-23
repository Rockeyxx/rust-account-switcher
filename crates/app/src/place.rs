//! The place of the window on the screen, and when it gets the focus.

use std::time::{Duration, Instant};

use raswitcher_core::settings::WindowPlace;
use slint::{
    PhysicalPosition, PhysicalSize,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};

/// At least this much of the title bar has to be on a screen, so that the window can be moved.
const GRIP: i32 = 80;

/// The user can go back and forth between two windows. Not each time is a reason to read all launchers.
const READ_AGAIN_AFTER: Duration = Duration::from_secs(3);

/// Says no to everything that comes too soon after the last yes.
#[derive(Default)]
struct Pause(Option<Instant>);

impl Pause {
    fn is_over(&mut self, now: Instant) -> bool {
        let over = self.0.is_none_or(|last| now - last >= READ_AGAIN_AFTER);
        if over {
            self.0 = Some(now);
        }
        over
    }
}

/// Calls `focused` when the user comes back to the window, but not twice within 3 seconds.
pub fn watch_focus(window: &slint::Window, mut focused: impl FnMut() + 'static) {
    let mut pause = Pause::default();
    window.on_winit_window_event(move |_, event| {
        if let WindowEvent::Focused(true) = event
            && pause.is_over(Instant::now())
        {
            focused();
        }
        EventResult::Propagate
    });
}

/// Nothing for a window that fills the screen or is in the taskbar, because its normal place is not
/// known then.
pub fn of_window(window: &slint::Window) -> Option<WindowPlace> {
    if window.is_maximized() || window.is_minimized() || window.is_fullscreen() {
        return None;
    }
    let (position, size) = (window.position(), window.size());
    (size.width > 0 && size.height > 0).then_some(WindowPlace {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    })
}

pub fn restore(window: &slint::Window, place: Option<WindowPlace>) {
    if let Some(place) = place.filter(|place| place.width > 0 && place.height > 0) {
        window.set_size(PhysicalSize::new(place.width, place.height));
        window.set_position(PhysicalPosition::new(place.x, place.y));
    }
}

/// Moves the window back if the screen it was on is gone.
pub fn keep_on_screen(window: &slint::Window) {
    let Some(place) = of_window(window) else {
        return;
    };
    let screens = window.with_winit_window(|window| {
        let screens = window.available_monitors().map(|screen| {
            let (at, size) = (screen.position(), screen.size());
            WindowPlace {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
            }
        });
        screens.collect::<Vec<_>>()
    });
    let screens = screens.unwrap_or_default();
    if let (Some(first), false) = (screens.first(), can_be_moved(place, &screens)) {
        let middle = |start: i32, screen: u32, window: u32| {
            start + (i64::from(screen) - i64::from(window)).max(0) as i32 / 2
        };
        window.set_position(PhysicalPosition::new(
            middle(first.x, first.width, place.width),
            middle(first.y, first.height, place.height),
        ));
    }
}

/// Whether the title bar is within reach of the mouse.
fn can_be_moved(window: WindowPlace, screens: &[WindowPlace]) -> bool {
    let end = |start: i32, length: u32| start.saturating_add_unsigned(length);
    screens.iter().any(|screen| {
        let left = window.x.max(screen.x);
        let right = end(window.x, window.width).min(end(screen.x, screen.width));
        right.saturating_sub(left) >= GRIP
            && window.y >= screen.y
            && window.y <= end(screen.y, screen.height).saturating_sub(GRIP / 2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_way_back_to_the_window_reads_nothing_again() {
        let begin = Instant::now();
        let mut pause = Pause::default();
        let at = [0, 1, 2, 3, 5, 6].map(|second| begin + Duration::from_secs(second));
        let read = at.map(|now| pause.is_over(now));
        assert_eq!(read, [true, false, false, true, false, true]);
    }

    const fn place(x: i32, y: i32, width: u32, height: u32) -> WindowPlace {
        WindowPlace {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_window_without_its_screen_cannot_be_moved() {
        const FIRST: WindowPlace = place(0, 0, 1920, 1080);
        const LEFT: WindowPlace = place(-1280, 0, 1280, 1024);
        for (window, screens, movable) in [
            (place(100, 100, 712, 632), &[FIRST][..], true),
            (place(-1000, 100, 712, 632), &[FIRST, LEFT], true),
            (place(-1000, 100, 712, 632), &[FIRST], false),
            // Half on the one and half on the other.
            (place(-300, 0, 712, 632), &[FIRST, LEFT], true),
            (place(1900, 100, 712, 632), &[FIRST], false),
            (place(100, 1070, 712, 632), &[FIRST], false),
            (place(100, -20, 712, 632), &[FIRST], false),
            (place(i32::MAX, i32::MIN, 712, 632), &[FIRST], false),
        ] {
            assert_eq!(can_be_moved(window, screens), movable, "{window:?}");
        }
    }
}
