#![cfg_attr(windows, windows_subsystem = "windows")]

use raswitcher::{views::Content, window::Window};

fn main() -> Result<(), slint::PlatformError> {
    Window::new(content())?.run()
}

/// Real accounts follow in step 2 of the design. Until then only the demo has any.
fn content() -> Content {
    #[cfg(feature = "demo")]
    if std::env::args().any(|option| option == "--demo") {
        return raswitcher::demo::accounts();
    }
    Content::default()
}
