//! The registry entry for Start with Windows. It is stored only there, not in `settings.json`.

use std::path::Path;

use raswitcher_core::{
    APP_NAME,
    error::Result,
    os::{Hive, Key, Registry, Value},
};

/// The programs that Windows starts at the sign-in of this user.
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The Task Manager writes here whether the user has turned one of them off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn key(path: &str) -> Key {
    Key::new(Hive::CurrentUser, path)
}

pub fn starts_with_windows(registry: &(impl Registry + ?Sized)) -> Result<bool> {
    let entry = registry.value(&key(RUN), APP_NAME)?;
    let turned_off = match registry.value(&key(APPROVED), APP_NAME)? {
        Some(Value::Binary(state)) => state.first().is_some_and(|state| state % 2 == 1),
        _ => false,
    };
    Ok(entry.is_some() && !turned_off)
}

pub fn start_with_windows(
    registry: &(impl Registry + ?Sized),
    program: &Path,
    on: bool,
) -> Result<()> {
    if on {
        let command = format!("\"{}\" --tray", program.display());
        registry.set_value(&key(RUN), APP_NAME, &Value::Text(command))?;
    } else {
        registry.delete_value(&key(RUN), APP_NAME)?;
    }
    // Without this, a program that was turned off in the Task Manager would stay off.
    registry.delete_value(&key(APPROVED), APP_NAME)
}

#[cfg(test)]
mod tests {
    use raswitcher_core::os::fake::Fake;

    use super::*;

    fn turn(system: &Fake, on: bool) {
        start_with_windows(system, Path::new(r"C:\Apps\RASwitcher\raswitcher.exe"), on).unwrap();
        assert_eq!(starts_with_windows(system).unwrap(), on);
    }

    #[test]
    fn it_is_off_at_first_and_leaves_nothing_behind() {
        let system = Fake::new("/unused");
        assert!(!starts_with_windows(&system).unwrap());
        turn(&system, true);
        let command = system.value(&key(RUN), "RASwitcher").unwrap();
        let wanted = r#""C:\Apps\RASwitcher\raswitcher.exe" --tray"#;
        assert_eq!(command, Some(Value::Text(wanted.into())));
        turn(&system, false);
        turn(&system, false);
        assert_eq!(system.registry(), []);
    }

    #[test]
    fn the_task_manager_can_turn_it_off() {
        let system = Fake::new("/unused");
        turn(&system, true);
        for (state, on) in [(2, true), (3, false), (6, true), (7, false)] {
            let state = Value::Binary([&[state], &[0; 11][..]].concat());
            system.set_value(&key(APPROVED), APP_NAME, &state).unwrap();
            assert_eq!(starts_with_windows(&system).unwrap(), on);
        }
        turn(&system, true);
    }
}
