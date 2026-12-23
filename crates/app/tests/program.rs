//! The whole program with the real Windows, as the user gets it: its window, its files, the icon
//! next to the clock and its start options. The launchers are copies of `examples/dummy_launcher.rs`
//! of `core` at the places where the real ones would be.
//!
//! This needs a PC on which nobody plays, so `cargo test` alone leaves it out. The sandbox and
//! GitHub's Windows machine are such PCs. On any other one it stops before it changes something.
//!
//! ```text
//! cargo build --package raswitcher-core --example dummy_launcher
//! cargo test --package raswitcher --test program -- --ignored
//! ```
#![cfg(all(windows, not(feature = "demo")))]
#![allow(unsafe_code)]

#[path = "program/pc.rs"]
mod pc;
#[path = "program/screen.rs"]
mod screen;

use std::time::Duration;

use pc::{Copy, HIDDEN, Pc, SHOWN};
use raswitcher::os::autostart;
use raswitcher_core::os::{Session, windows::Windows};
use screen::{DOWN, ENTER, TAB, within};

/// More than any step here takes. A switch waits 5 seconds before it looks who is signed in.
const PATIENCE: Duration = Duration::from_secs(25);
const LOOK_FOR_UPDATE: &str = r#"ignored doing="look_for_update" "#;

#[test]
#[ignore = "it uses the folders of the real launchers, so it runs only on a PC for tests"]
fn the_whole_program() {
    let pc = Pc::new();
    pc.add_two_accounts();
    assert_eq!(pc.signed_in(), "grizzly");

    // The first start finds the launchers and shows them.
    let mut app = Copy::start(&[]);
    let window = app.window();
    let (shown, hidden) = pc.found();
    assert_eq!(shown, SHOWN);
    assert_eq!(hidden, HIDDEN);
    screen::shows(
        window,
        &SHOWN.map(raswitcher_core::recipe::catalog::shown_name),
    );

    screen::key(window, DOWN);
    screen::key(window, ENTER);
    assert!(within(PATIENCE, || pc.uses("coyote") == 1), "{}", pc.log());
    assert_eq!(pc.signed_in(), "coyote");
    assert!(!pc.has_note());

    // The switch has ended when all launchers were read again, and only then the window takes keys.
    std::thread::sleep(Duration::from_secs(2));

    // The app ends while it writes the next login, and only half of the change is done.
    let lock = pc.lock_login();
    screen::key(window, DOWN);
    screen::key(window, ENTER);
    assert!(within(PATIENCE, || pc.has_note()), "{}", pc.log());
    app.kill();
    drop(lock);
    pc.delete_login();
    // Somebody opens the launcher before the app is there again, so it asks before it closes it.
    pc.open_launcher();
    // Without the warning, Windows does not start the app every day.
    assert!(!pc::has_daily_task());
    pc.turn_warning_on();
    let mut app = Copy::start(&[]);
    let window = app.window();
    assert!(within(PATIENCE, pc::has_daily_task), "{}", pc.log());
    std::thread::sleep(Duration::from_secs(2));
    assert!(pc.has_note() && pc.launcher_runs());
    assert_eq!(pc.signed_in(), "");
    // "Leave it" has the keyboard, and "Sign Coyote in" is next to it.
    screen::key(window, TAB);
    screen::key(window, ENTER);
    assert!(within(PATIENCE, || !pc.has_note()), "{}", pc.log());
    assert_eq!(pc.signed_in(), "coyote");

    // The icon stays, and a second copy brings the window back.
    screen::close(window);
    assert!(within(PATIENCE, || !app.has_window()));
    assert!(Copy::start(&["--tray"]).ends_well());
    assert!(!app.has_window());
    assert!(Copy::start(&["--link", "raswitcher:renew?code=a1B2"]).ends_well());
    assert!(app.has_window());
    assert!(Copy::start(&["--quit"]).ends_well());
    assert!(app.ends_well());

    // The uninstaller ends the app and leaves no start entry and no daily task behind.
    autostart::start_with_windows(&Windows, pc::program(), true).unwrap();
    let mut app = Copy::start(&["--tray"]);
    std::thread::sleep(Duration::from_secs(2));
    assert!(app.runs() && !app.has_window());
    assert!(Copy::start(&["--uninstall"]).ends_well());
    assert!(app.ends_well());
    assert!(!autostart::starts_with_windows(&Windows).unwrap());
    assert!(!pc::has_daily_task());

    println!("reading all launchers again took {:?}", pc.reading());
    // The program asks GitHub once a day for a newer version, but never with administrator rights,
    // which it has on GitHub's machine. Without the internet, as in the sandbox, or before the first
    // release, that fails, and this may be the only thing that does.
    assert_eq!(pc.looked_for_update(), !Windows.is_elevated());
    let log = pc.log();
    let others = log.lines().filter(|line| !line.contains(LOOK_FOR_UPDATE));
    for line in others {
        for bad in ["left_out", "ignored", "Unexpected"] {
            assert!(!line.contains(bad), "{log}");
        }
    }

    // The daily check has no window. It ends by itself or, if Windows shows no notification here,
    // when it is asked to.
    let mut check = Copy::start(&["--daily"]);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!check.has_window());
    assert!(Copy::start(&["--quit"]).ends_well());
    assert!(check.ends_well());
}
