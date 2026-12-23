//! Imports two accounts of every launcher and switches between them.

use std::fs;
use std::path::{Path, PathBuf};

use raswitcher_core::accounts::Account;
use raswitcher_core::import::accounts::{Found, Imported, State};

use crate::pc::{Pc, id_of};
use crate::samples::{Sample, for_each};
use crate::tcno::Tcno;

pub fn tcno<'a>(tcno: &'a Tcno, pc: &'a Pc) -> raswitcher_core::import::accounts::Tcno<'a> {
    raswitcher_core::import::accounts::Tcno {
        data: tcno.data(),
        system: &*pc.system,
        steam: None,
        has_launcher: &|_| true,
    }
}

pub fn list(from: &Tcno, pc: &Pc) -> Vec<Found> {
    let list = tcno(from, pc)
        .list(&pc.jobs.accounts.read().unwrap())
        .unwrap();
    assert_eq!(list.unreadable, [""; 0]);
    list.accounts
}

/// Imports everything that is ready.
pub fn import(from: &Tcno, pc: &Pc) -> Vec<Imported> {
    let ready = list(from, pc)
        .into_iter()
        .filter(|a| a.state == State::Ready);
    let chosen: Vec<_> = ready.map(|a| (a.launcher.to_owned(), a.id)).collect();
    import_these(&tcno(from, pc), pc, &chosen, &mut |_| {}).unwrap()
}

/// Imports these, and lets the next job begin.
pub fn import_these(
    from: &raswitcher_core::import::accounts::Tcno,
    pc: &Pc,
    chosen: &[(String, String)],
    next: &mut dyn FnMut(&Found),
) -> raswitcher_core::error::Result<Vec<Imported>> {
    from.import(&pc.jobs, chosen, next)
        .map(|(imported, _)| imported)
}

/// A PC with two accounts that only TcNo has saved. Grizzly is signed in. `save` gets the PC while an
/// account is signed in, and its ID and name.
pub fn pc_with_tcno(sample: &'static Sample, mut save: impl FnMut(&Pc, &str, &str)) -> Pc {
    let mut pc = Pc::with_two_accounts(sample);
    for user in ["coyote", "grizzly"] {
        assert_eq!(pc.switch_to(user), format!("switched to {user}"));
        pc.close_launcher();
        save(&pc, &pc.id(user), user);
    }
    let pc = pc.copied();
    fs::remove_dir_all(pc.app()).unwrap();
    pc
}

fn accounts(pc: &Pc) -> Vec<Account> {
    pc.jobs.accounts.read().unwrap().of(pc.sample.key).to_vec()
}

#[test]
fn version_4_of_every_launcher() {
    for_each(|sample| {
        let key = sample.key;
        let from = Tcno::new();
        let mut pc = pc_with_tcno(sample, |pc, id, user| from.save(pc, id, user));
        // The launcher has given out a new login since then, and the older copy must not replace it.
        pc.sign_in("grizzly");
        pc.remember("grizzly");
        let before = from.everything();
        let live = pc.snapshot();

        let states: Vec<_> = list(&from, &pc)
            .iter()
            .map(|a| (a.name.clone(), a.state))
            .collect();
        let ready = |name: &str| (name.to_owned(), State::Ready);
        assert_eq!(states, [ready("grizzly"), ready("coyote")], "{key}");
        for imported in import(&from, &pc) {
            assert!(imported.result.is_ok(), "{key}: {:?}", imported.result);
        }
        assert!(
            pc.snapshot() == live,
            "{key}: the import has changed the launcher"
        );
        assert_eq!(pc.unfinished(), [""; 0], "{key}");
        let names: Vec<_> = accounts(&pc)
            .into_iter()
            .map(|a| (a.label, a.order))
            .collect();
        assert_eq!(
            names,
            [("grizzly".into(), Some(0)), ("coyote".into(), Some(1))],
            "{key}"
        );
        assert!(
            list(&from, &pc)
                .iter()
                .all(|a| a.state == State::AlreadyHere)
        );

        for user in ["coyote", "grizzly"] {
            assert_eq!(pc.switch_to(user), format!("switched to {user}"), "{key}");
            pc.close_launcher();
            assert_eq!(pc.differences(user), "", "{key}, {user}");
        }
        assert_eq!(accounts(&pc).len(), 2, "{key}");
        assert!(
            from.everything() == before,
            "{key}: TcNo's folder has changed"
        );
    });
}

#[test]
fn the_older_version_of_every_launcher_that_it_knew() {
    let tested = std::sync::atomic::AtomicUsize::new(0);
    for_each(|sample| {
        let key = sample.key;
        let from = Tcno::new();
        let mut copied: Vec<Vec<PathBuf>> = Vec::new();
        let mut is_known = true;
        let mut pc = pc_with_tcno(sample, |pc, id, user| {
            // Today's recipe finds the real ID of some of them.
            let has_real_id = id.ends_with("@example.com") || id == id_of(user);
            let id = match Tcno::made_up_ids(key) && has_real_id {
                true => format!("{user}MadeUpId"),
                false => id.to_owned(),
            };
            match from.save_older(pc, &id, user) {
                Some(files) => copied.push(files),
                None => is_known = false,
            }
        });
        if !is_known {
            return;
        }
        tested.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let before = from.everything();
        let states: Vec<_> = list(&from, &pc).iter().map(|a| a.state).collect();
        if key == "Rockstar" {
            // It did not save the file that says whose login it is.
            assert_eq!(states, [State::NeedsSignIn; 2]);
            return;
        }
        assert_eq!(states, [State::Ready; 2], "{key}");
        for imported in import(&from, &pc) {
            assert!(imported.result.is_ok(), "{key}: {:?}", imported.result);
        }
        for user in ["coyote", "grizzly", "coyote"] {
            assert_eq!(pc.switch_to(user), format!("switched to {user}"), "{key}");
            pc.close_launcher();
        }
        assert_eq!(accounts(&pc).len(), 2, "{key}");
        let copied: Vec<_> = copied[0]
            .iter()
            .map(|file| file.file_name().unwrap())
            .collect();
        for difference in pc.differences("coyote").lines() {
            // This version could not save numbers.
            if key == "Magic Arena" && difference.contains("mtga:unity.coyote_h1") {
                continue;
            }
            let gone = difference.strip_suffix(" is gone").unwrap_or_default();
            let name = Path::new(gone).file_name();
            let is_in_copy = name.is_none_or(|name| copied.contains(&name));
            assert!(!is_in_copy, "{key}: {difference}");
        }
        assert!(
            from.everything() == before,
            "{key}: TcNo's folder has changed"
        );
    });
    assert_eq!(tested.into_inner(), 20);
}
