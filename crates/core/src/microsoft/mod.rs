//! The Xbox app and the Microsoft Store, two launchers with an account each. A switch in one never
//! changes the account of the other.
//!
//! Windows keeps the logins itself, so both launchers only write which account is in use. There is
//! one link that Windows makes: when the account of the Store changes, the Xbox app can sign itself
//! out. `store.rs` protects the Xbox profile from that.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::error::{Error, Problem, Result};
use crate::games::{self, Closes};
use crate::launcher::{Answers, Found};
use crate::os::{Close, CloseMethod, Owner, Program, System, wait_until};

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

/// Windows opens the app by the name of its package, so the folder stands for the program too.
fn find(system: &dyn System, app: &str) -> Option<Found> {
    let folder = system.package_folder(app)?;
    Some(Found {
        program: folder.clone(),
        folder,
    })
}

/// The running programs of these apps that belong to this Windows user.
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
    Ok(!programs(system, &[app])?.is_empty())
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

/// Ends the programs of these apps. Their parts can start each other again, so it goes on until all
/// of them have been gone for 2 seconds.
fn close(system: &dyn System, apps: &[&str]) -> Result<()> {
    if programs(system, apps)?.is_empty() {
        return Ok(());
    }
    let end = system.now() + CLOSES_WITHIN;
    let mut gone_since = None;
    loop {
        let now = system.now();
        if programs(system, apps)?.is_empty() {
            if now - *gone_since.get_or_insert(now) >= STAYS_FOR {
                return Ok(());
            }
        } else if now >= end {
            return Err(Problem::DidNotClose.into());
        } else {
            gone_since = None;
            match end_programs(system, apps) {
                // It is tried again until the time is over.
                Ok(()) | Err(Error::Problem(Problem::DidNotClose)) => {}
                Err(error) => return Err(error),
            }
        }
        system.sleep(PAUSE);
    }
}

fn end_programs(system: &dyn System, apps: &[&str]) -> Result<()> {
    let mut all = system.programs()?;
    all.retain(|p| p.owner == Owner::User);
    let (own, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| is_of(system, p, apps));
    // An app can use a program of Windows, such as the one that shows web pages. Other apps use it
    // too, so it is not closed by its name. It ends together with the program that has started it.
    let shared: BTreeSet<String> = others.iter().map(|p| p.name.to_lowercase()).collect();
    let names = own.into_iter().map(|p| p.name);
    let names: BTreeSet<String> = names
        .filter(|n| !shared.contains(&n.to_lowercase()))
        .collect();
    let folder = apps.iter().find_map(|app| system.package_folder(app));
    system.close(&Close {
        names: names.into_iter().collect(),
        folder: folder.unwrap_or_default(),
        method: CloseMethod::End,
    })
}

/// Opens the app and waits until one of its programs runs.
fn open(system: &dyn System, app: &str) -> Result<()> {
    system.open_package(app)?;
    if wait_until(system, APPEARS_WITHIN, || is_open(system, app))? {
        Ok(())
    } else {
        Err(Problem::DidNotStart.into())
    }
}

/// Notices a sign-in: another account than at the start, or any account after nobody was signed in.
struct SignIns {
    first: Option<String>,
    signed_out: bool,
}

impl SignIns {
    fn from(first: Option<String>) -> Self {
        Self {
            signed_out: first.is_none(),
            first,
        }
    }

    /// Whether this account has signed in since the start.
    fn is_new(&mut self, now: Option<&str>) -> bool {
        self.signed_out |= now.is_none();
        now.is_some() && (self.signed_out || now != self.first.as_deref())
    }
}
