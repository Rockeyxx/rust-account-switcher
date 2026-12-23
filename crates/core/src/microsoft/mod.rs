//! The Xbox app and the Microsoft Store, two launchers with an account each. A switch in one never
//! changes the account of the other.
//!
//! Windows keeps the logins itself, so both launchers only write which account is in use. There is
//! one link that Windows makes: when the account of the Store changes, the Xbox app can sign itself
//! out. `store.rs` protects the Xbox profile from that.

use std::time::Duration;

use crate::error::{Error, Problem, Result};
use crate::games::{self, Closes};
use crate::launcher::{Answers, Found, Job, Step};
use crate::os::{Owner, Program, System, wait_until};

pub mod accounts;
pub mod gaming_services;
pub mod store;
pub mod xbox;

pub use store::Store;
pub use xbox::Xbox;

/// The family names of the two Store packages.
pub const XBOX_APP: &str = "Microsoft.GamingApp_8wekyb3d8bbwe";
pub const STORE_APP: &str = "Microsoft.WindowsStore_8wekyb3d8bbwe";

const PAUSE: Duration = Duration::from_millis(500);
const CLOSES_WITHIN: Duration = Duration::from_secs(20);
const APPEARS_WITHIN: Duration = Duration::from_secs(15);
/// How long something has to stay the same before the app believes it.
const STAYS_FOR: Duration = Duration::from_secs(2);

/// Windows runs parts of many apps in these programs of its own. Such a helper has the package name
/// of the app, and it can run on after the app was closed. So it does not show that the app is open.
///
/// It is not known whether a helper writes the login. So a job closes them too, and none may run
/// while it writes.
const HELPERS: [&str; 3] = [
    "RuntimeBroker.exe",
    "backgroundTaskHost.exe",
    "msedgewebview2.exe",
];

/// Windows opens the app by the name of its package, so the folder stands for the program too.
fn find(system: &dyn System, app: &str) -> Option<Found> {
    let folder = system.package_folder(app)?;
    Some(Found {
        program: folder.clone(),
        folder,
    })
}

/// The running programs of these apps that belong to this Windows user, with their helpers.
fn programs(system: &dyn System, apps: &[&str]) -> Result<Vec<Program>> {
    let mut programs = system.programs()?;
    programs.retain(|p| p.owner == Owner::User && is_of(system, p, apps));
    Ok(programs)
}

fn is_of(system: &dyn System, program: &Program, apps: &[&str]) -> bool {
    let package = system.package_of(program.id);
    package.is_some_and(|package| apps.iter().any(|app| app.eq_ignore_ascii_case(&package)))
}

fn is_open(system: &dyn System, app: &str) -> Result<bool> {
    let is_helper = |p: &Program| HELPERS.iter().any(|h| h.eq_ignore_ascii_case(&p.name));
    Ok(!programs(system, &[app])?.iter().all(is_helper))
}

/// Does `change`, and fails if a program of this app has run before or after it.
fn while_closed(system: &dyn System, app: &str, change: impl FnOnce() -> Result<()>) -> Result<()> {
    let is_closed = || match programs(system, &[app])?.is_empty() {
        true => Ok(()),
        false => Err(Error::unexpected("the app was started in between")),
    };
    is_closed()?;
    change()?;
    is_closed()
}

/// Stops the job if something runs that a switch would harm.
fn check_programs(system: &dyn System, apps: &[&str], answers: &Answers) -> Result<()> {
    let open = programs(system, apps)?;
    let names: Vec<String> = open.iter().map(|p| p.name.clone()).collect();
    let closes = Closes {
        kind: games::Kind::Other,
        names: &names,
        folder: std::path::Path::new(""),
    };
    games::ask_before_closing(system, closes, &[], answers)?;
    if open.iter().any(|p| system.needs_administrator_to_end(p.id)) {
        return Err(Problem::RunsAsAdministrator.into());
    }
    Ok(())
}

/// Ends the programs of these apps and their helpers. They can start each other again, so it goes on
/// until all of them have been gone for 2 seconds.
fn close(system: &dyn System, apps: &[&str]) -> Result<()> {
    if programs(system, apps)?.is_empty() {
        return Ok(());
    }
    let end = system.now() + CLOSES_WITHIN;
    let mut gone_since = None;
    loop {
        let now = system.now();
        let left = programs(system, apps)?;
        if left.is_empty() {
            if now - *gone_since.get_or_insert(now) >= STAYS_FOR {
                return Ok(());
            }
        } else if now >= end {
            return Err(Problem::did_not_close(left.into_iter().map(|p| p.name)).into());
        } else {
            gone_since = None;
            match system.end_packages(apps) {
                // It is tried again until the time is over.
                Ok(()) | Err(Error::Problem(Problem::DidNotClose(_))) => {}
                Err(error) => return Err(error),
            }
        }
        system.sleep(PAUSE);
    }
}

/// Opens the app and waits until one of its own programs runs.
fn open(system: &dyn System, app: &str) -> Result<()> {
    system.open_package(app)?;
    if wait_until(system, APPEARS_WITHIN, || is_open(system, app))? {
        Ok(())
    } else {
        Err(Problem::DidNotStart.into())
    }
}

/// Notices a sign-in: another account than at the start, or any account after nobody was signed in.
/// Also shows the user which step comes next.
struct SignIns {
    first: Option<String>,
    signed_out: bool,
    shown: Step,
}

impl SignIns {
    /// `shown` is the step with which `switch.rs` begins to wait.
    fn from(first: Option<String>, shown: Step) -> Self {
        Self {
            signed_out: first.is_none(),
            first,
            shown,
        }
    }

    /// Whether this account has signed in since the start.
    fn is_new(&mut self, now: Option<&str>) -> bool {
        self.signed_out |= now.is_none();
        now.is_some() && (self.signed_out || now != self.first.as_deref())
    }

    /// The same while the job waits for the user.
    fn look(&mut self, now: Option<&str>, job: &Job<'_>) -> bool {
        let is_new = self.is_new(now);
        if !is_new {
            let step = match now.is_some() {
                true => Step::WaitingForSignOut,
                false => Step::WaitingForSignIn,
            };
            self.show(step, job);
        }
        is_new
    }

    fn show(&mut self, step: Step, job: &Job<'_>) {
        if self.shown != step {
            self.shown = step;
            job.progress.step(step);
        }
    }
}
