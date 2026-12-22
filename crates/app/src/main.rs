#![cfg_attr(windows, windows_subsystem = "windows")]

use std::sync::Arc;

use raswitcher::{clock::PcClock, start::Start, window::Window, worker::Nothing};
use slint::PlatformError;

fn main() -> Result<(), PlatformError> {
    let options: Vec<_> = std::env::args_os().skip(1).collect();
    let options: Vec<_> = options.iter().map(|o| o.to_str().unwrap_or("?")).collect();
    match Start::of(&options) {
        #[cfg(feature = "demo")]
        Start::Demo => demo(),
        // Real accounts follow in step 2 of the design.
        Start::Window | Start::Renew(_) | Start::Resume { .. } => {
            Window::new(Arc::new(Nothing(PcClock::new(0))))?.run()
        }
        // These need parts of the app that do not exist yet.
        Start::Tray | Start::Daily | Start::Quit | Start::Uninstall => Ok(()),
    }
}

#[cfg(feature = "demo")]
fn demo() -> Result<(), PlatformError> {
    use raswitcher::demo::{Demo, show_problems_with_f9};
    let window = Window::new(Arc::new(Demo::accounts().with_variables()))?;
    show_problems_with_f9(&window);
    window.run()
}
