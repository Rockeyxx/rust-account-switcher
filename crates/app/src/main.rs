#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> Result<(), slint::PlatformError> {
    #[cfg(feature = "demo")]
    if std::env::args().any(|option| option == "--demo") {
        use raswitcher::demo::{Demo, show_problems_with_f9};
        let demo = Demo::accounts().with_variables();
        let window = raswitcher::window::Window::new(std::sync::Arc::new(demo))?;
        show_problems_with_f9(&window);
        return window.run();
    }
    raswitcher::window::Window::new(std::sync::Arc::new(raswitcher::worker::Nothing(
        raswitcher::clock::PcClock::new(0),
    )))?
    .run()
}
