//! What must not happen in an import, with one or two launchers for each rule.

use std::fs;
use std::path::Path;

use raswitcher_core::accounts::{Account, Accounts};
use raswitcher_core::error::{Error, Problem};
use raswitcher_core::fsutil;
use raswitcher_core::import::accounts::State;
use raswitcher_core::os::{Clock, Folder, Folders, Session};
use serde_json::json;

use crate::launchers::{import, import_these, list, pc_with_tcno, tcno};
use crate::pc::{Pc, change_freely};
use crate::samples::sample;
use crate::tcno::Tcno;

const JAGEX: &str = "LoginCache/Jagex";

/// A PC with Jagex's launcher, whose accounts have only made-up IDs. TcNo has these accounts.
fn jagex(accounts: &[(&str, &str)]) -> (Pc, Tcno) {
    let from = Tcno::new();
    let pc = pc_with_tcno(sample("Jagex"), |pc, _, user| {
        if user == "coyote" {
            for (id, name) in accounts {
                from.save(pc, id, name);
                from.write(&format!("{JAGEX}/{name}/TcNoAccSwitcher-ID.instance"), id);
            }
        }
    });
    (pc, from)
}

fn states(from: &Tcno, pc: &Pc) -> Vec<(String, State)> {
    let accounts = list(from, pc).into_iter();
    accounts
        .map(|account| (account.name, account.state))
        .collect()
}

fn state(name: &str, state: State) -> (String, State) {
    (name.into(), state)
}

/// The names of the accounts in the app's list.
fn names(pc: &Pc) -> Vec<String> {
    let accounts = pc.jobs.accounts.read().unwrap();
    let accounts = accounts.of(pc.sample.key).iter();
    accounts.map(|account| account.label.clone()).collect()
}

#[test]
fn an_account_that_is_here_keeps_its_login() {
    let (pc, from) = jagex(&[("Nova1", "nova")]);
    import(&from, &pc);
    let account = pc.account("nova");
    let saved = || {
        let work = pc.jobs.vault.open("Jagex", &account.file).unwrap();
        raswitcher_core::import::saved::files_in(work.path()).unwrap()
    };
    let (before, files) = (saved(), from.path().join(JAGEX).join("nova"));
    for (path, (content, _)) in from.everything() {
        if path.starts_with(&files) && content.is_some() {
            fs::write(path, "another login of nova").unwrap();
        }
    }
    // The same ID with other capital letters.
    from.write(
        &format!("{JAGEX}/nova/TcNoAccSwitcher-ID.instance"),
        "nOVA1",
    );
    assert_eq!(states(&from, &pc), [state("nova", State::AlreadyHere)]);
    let chosen = [("Jagex".to_owned(), "Nova1".to_owned())];
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |_| {});
    assert!(imported.unwrap()[0].result.is_err());
    assert_eq!(saved(), before);
    assert_eq!(pc.saved_logins(), 1);
}

#[test]
fn an_account_that_tcno_has_twice_comes_once() {
    let from = Tcno::new();
    // Version 4 saves Discord under the real ID and keeps the entry of the C# version.
    let pc = pc_with_tcno(sample("Discord"), |pc, id, user| {
        if user == "coyote" {
            from.save(pc, id, "by version 4");
            from.save(pc, "MadeUpId", "older");
        }
    });
    let accounts = list(&from, &pc);
    assert_eq!(states(&from, &pc), [state("by version 4", State::Ready)]);
    assert_eq!(import(&from, &pc)[0].account, accounts[0]);
    assert_eq!(names(&pc), ["by version 4"]);
}

#[test]
fn an_id_can_have_any_character() {
    let id = r"..\..\a/b:*?";
    let (pc, from) = jagex(&[(id, "nova"), ("../outside", "lynx")]);
    // The second ID would lead to this picture.
    from.write("wwwroot/img/profiles/jagex/a.png", "");
    from.write("wwwroot/img/profiles/outside.png", "made up");
    from.write("wwwroot/img/profiles/outside.manual_profile", "");
    let imported = import(&from, &pc);
    assert!(imported.iter().all(|imported| imported.result.is_ok()));
    assert!(imported.iter().all(|i| i.account.picture.is_none()));
    assert_eq!(names(&pc), ["lynx", "nova"]);
    assert_eq!(pc.id("nova"), id);
}

#[test]
fn a_login_that_is_not_complete_needs_a_new_sign_in() {
    let (pc, from) = jagex(&[("a", "no folder"), ("b", "only the ID"), ("c", "good")]);
    let folder = |name: &str| from.path().join(JAGEX).join(name);
    fs::remove_dir_all(folder("no folder")).unwrap();
    fs::remove_dir_all(folder("only the ID")).unwrap();
    from.write(
        &format!("{JAGEX}/only the ID/TcNoAccSwitcher-ID.instance"),
        "b",
    );
    let expected = [
        state("good", State::Ready),
        state("only the ID", State::NeedsSignIn),
        state("no folder", State::NeedsSignIn),
    ];
    assert_eq!(states(&from, &pc), expected);
    // Also if the window asks for it.
    let chosen = [("Jagex".to_owned(), "b".to_owned())];
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |_| {});
    assert!(imported.unwrap()[0].result.is_err());
    assert_eq!(names(&pc), [""; 0]);
}

#[test]
fn nothing_is_read_outside_of_the_folder_of_an_account() {
    let (pc, from) = jagex(&[("a", "linked"), ("b", "with a link"), ("c", "good")]);
    let folder = from.path().join(JAGEX);
    let other = tempfile::tempdir().unwrap();
    fs::rename(folder.join("linked"), other.path().join("login")).unwrap();
    link(&other.path().join("login"), &folder.join("linked"));
    link(other.path(), &folder.join("with a link/more"));
    // A name that would lead to the folder of another account, or out of all of them.
    let list = json!({"ids": {
        "a": "linked", "b": "with a link", "c": "good", "d": "../Jagex/good", "e": "..", "f": "good/.."
    }});
    fs::write(folder.join("ids.json"), list.to_string()).unwrap();
    let ready = |(_, state): &(String, State)| *state == State::Ready;
    let mut found = states(&from, &pc);
    found.retain(ready);
    assert_eq!(found, [state("good", State::Ready)]);
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) {
    std::os::windows::fs::symlink_dir(to, at).unwrap();
}

#[test]
fn one_that_fails_leaves_nothing_and_the_others_come() {
    let (pc, from) = jagex(&[("a", "nova"), ("b", "lynx"), ("c", "puma")]);
    let chosen = ["a", "b", "c"].map(|id| ("Jagex".to_owned(), id.to_owned()));
    let is_lynx = std::rc::Rc::new(std::cell::Cell::new(false));
    let now = is_lynx.clone();
    fsutil::before_change(Some(Box::new(move |path| {
        match now.get() && !path.exists() {
            true => Err(std::io::ErrorKind::StorageFull.into()),
            false => Ok(()),
        }
    })));
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |account| {
        is_lynx.set(account.name == "lynx");
    });
    change_freely();
    let results = imported.unwrap().into_iter();
    let results: Vec<_> = results
        .map(|i| (i.account.name, i.result.is_ok()))
        .collect();
    let expected = [("puma", true), ("lynx", false), ("nova", true)];
    assert_eq!(
        results,
        expected.map(|(name, is_ok)| (name.to_owned(), is_ok))
    );
    assert_eq!(names(&pc), ["puma", "nova"]);
    assert_eq!(pc.saved_logins(), 2);
    assert_eq!(pc.unfinished(), [""; 0]);
}

#[test]
fn a_login_that_tcno_changes_meanwhile_is_not_taken() {
    let (pc, from) = jagex(&[("a", "nova")]);
    let file = from.path().join(JAGEX).join("nova/new file");
    fsutil::before_change(Some(Box::new(move |_| fs::write(&file, "from TcNo"))));
    let imported = import(&from, &pc);
    change_freely();
    assert!(imported[0].result.is_err());
    assert_eq!(names(&pc), [""; 0]);
    // Now it is complete.
    assert!(import(&from, &pc)[0].result.is_ok());
}

#[test]
fn a_login_that_tcno_has_replaced_since_the_list_is_checked_again() {
    let (pc, from) = jagex(&[("a", "nova"), ("b", "lynx")]);
    let chosen = ["a", "b"].map(|id| ("Jagex".to_owned(), id.to_owned()));
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |account| {
        let login = from.path().join(JAGEX).join(&account.name);
        if account.name == "lynx" {
            // What is left has no part of a login.
            fs::remove_dir_all(&login).unwrap();
            fs::create_dir(&login).unwrap();
        }
        fs::write(login.join("TcNoAccSwitcher-ID.instance"), "c").unwrap();
    });
    let imported = imported.unwrap();
    assert!(imported[0].result.is_err());
    assert_eq!(imported[1].result.as_ref().unwrap().id, "c");
    assert_eq!(names(&pc), ["nova"]);
    assert_eq!(pc.saved_logins(), 1);
}

#[test]
fn a_login_without_an_entry_in_the_list_is_removed() {
    let (pc, from) = jagex(&[("a", "nova")]);
    let chosen = [("Jagex".to_owned(), "a".to_owned())];
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |account| {
        let account = Account {
            id: account.id.clone(),
            ..Account::default()
        };
        let add = |accounts: &mut Accounts| accounts.of_mut("Jagex").push(account);
        pc.jobs.accounts.change(add).unwrap();
    });
    assert!(imported.unwrap()[0].result.is_err());
    assert_eq!(pc.saved_logins(), 0);
}

/// Oculus is hidden if the newer Meta Horizon Link is there.
#[test]
fn accounts_of_a_launcher_that_is_not_shown_are_not_copied() {
    let (pc, from) = jagex(&[("a", "nova"), ("b", "no login")]);
    fs::remove_dir_all(from.path().join(JAGEX).join("no login")).unwrap();
    let without = raswitcher_core::import::accounts::Tcno {
        has_launcher: &|launcher| launcher != "Jagex",
        ..tcno(&from, &pc)
    };
    let states = || {
        let list = without.list(&pc.jobs.accounts.read().unwrap()).unwrap();
        let states = list.accounts.into_iter().map(|account| account.state);
        states.collect::<Vec<_>>()
    };
    assert_eq!(states(), [State::NoLauncher; 2]);
    // Also if the window asks for it.
    let chosen = [("Jagex".to_owned(), "a".to_owned())];
    let imported = import_these(&without, &pc, &chosen, &mut |_| {}).unwrap();
    assert!(imported[0].result.is_err());
    assert_eq!(names(&pc), [""; 0]);
    assert!(import(&from, &pc)[0].result.is_ok());
    assert_eq!(states(), [State::NoLauncher, State::AlreadyHere]);
}

#[test]
fn encrypted_accounts_are_not_imported() {
    let (pc, from) = jagex(&[("a", "nova")]);
    from.write(
        "Security/security.json",
        r#"{"savedAccountDataEncrypted":true}"#,
    );
    let accounts = pc.jobs.accounts.read().unwrap();
    let encrypted = |error: Error| matches!(error, Error::Problem(Problem::TcnoEncrypted));
    assert!(encrypted(tcno(&from, &pc).list(&accounts).unwrap_err()));
    let chosen = [("Jagex".to_owned(), "a".to_owned())];
    let imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |_| {});
    assert!(encrypted(imported.unwrap_err()));
    // TcNo's password alone changes nothing.
    from.write(
        "Security/security.json",
        r#"{"savedAccountDataEncrypted":false}"#,
    );
    assert_eq!(states(&from, &pc), [state("nova", State::Ready)]);
}

#[test]
fn no_other_job_runs_at_the_same_time() {
    let (pc, from) = jagex(&[("a", "nova")]);
    let guard = pc.system.begin_job().unwrap();
    let imported = import_these(&tcno(&from, &pc), &pc, &[], &mut |_| {});
    let problem = imported.unwrap_err();
    assert!(matches!(problem, Error::Problem(Problem::BusyForOtherUser)));
    drop(guard);

    let nova = [("Jagex".to_owned(), "a".to_owned())];
    let imported = tcno(&from, &pc).import(&pc.jobs, &nova, &mut |_| {});
    let (imported, guard) = imported.unwrap();
    assert!(imported[0].result.is_ok());
    // The window still adds the pictures.
    assert!(pc.system.begin_job().unwrap().is_none());
    drop(guard);
    assert!(pc.system.begin_job().unwrap().is_some());
}

#[test]
fn only_a_picture_that_the_user_has_chosen_comes_along() {
    let (pc, from) = jagex(&[("a", "nova"), ("b", "lynx"), ("c", "puma")]);
    let pictures = "wwwroot/img/profiles/jagex";
    for name in [
        "a.png",
        "a.manual_profile",
        "b.png",
        "c.webm",
        "c.manual_profile",
    ] {
        from.write(&format!("{pictures}/{name}"), "made up");
    }
    let imported = import(&from, &pc);
    let pictures = imported.into_iter().map(|i| i.account.picture);
    let pictures: Vec<_> = pictures.collect();
    let of_nova = from.path().join("wwwroot/img/profiles/jagex/a.png");
    assert_eq!(pictures, [None, None, Some(of_nova)]);
}

#[test]
fn one_damaged_list_does_not_hide_the_others() {
    let (pc, from) = jagex(&[("a", "nova")]);
    from.write("LoginCache/Discord/ids.json", "{");
    let accounts = pc.jobs.accounts.read().unwrap();
    let list = tcno(&from, &pc).list(&accounts).unwrap();
    assert_eq!(list.unreadable, ["Discord"]);
    assert_eq!(list.accounts.len(), 1);
}

#[test]
fn later_imports_come_after_the_earlier_ones() {
    let (pc, from) = jagex(&[("a", "nova"), ("b", "lynx")]);
    let import = |id: &str| {
        let chosen = [("Jagex".to_owned(), id.to_owned())];
        let mut imported = import_these(&tcno(&from, &pc), &pc, &chosen, &mut |_| {}).unwrap();
        imported.remove(0).result.unwrap().order.unwrap()
    };
    assert!(import("a") < import("b"));
}

#[test]
fn steam_accounts_that_steam_has_lost() {
    let (pc, from) = jagex(&[]);
    let id = |number: u64| (76_561_197_960_265_728 + number).to_string();
    let entry = |number: u64, login: &str, name: &str| json!({ "steamId64": id(number), "accountName": login, "personaName": name });
    let list = json!({"version": 1, "entries": [
        entry(1, "nova", "Nova"), entry(2, "lynx", "Lynx"), entry(3, "", "Puma"), entry(1, "again", "Again"),
        { "steamId64": "not an ID", "accountName": "x" },
    ]});
    from.write("LoginCache/Steam/accounts.json", list.to_string());
    // Without Steam nobody can say what it has lost.
    assert_eq!(states(&from, &pc), []);

    let steam = pc.system.folder(Folder::Local).unwrap().join("Steam");
    let program = steam.join(raswitcher_core::steam::root::program_name(&*pc.system));
    fs::create_dir_all(steam.join("config")).unwrap();
    fs::write(&program, "").unwrap();
    let users = format!(
        "\"users\"\n{{\n\"{}\"\n{{\n\"AccountName\" \"lynx\"\n}}\n}}\n",
        id(2)
    );
    fs::write(steam.join("config/loginusers.vdf"), users).unwrap();
    let from_tcno = raswitcher_core::import::accounts::Tcno {
        steam: Some(&program),
        ..tcno(&from, &pc)
    };
    let accounts = from_tcno
        .list(&pc.jobs.accounts.read().unwrap())
        .unwrap()
        .accounts;
    let found: Vec<_> = accounts.iter().map(|a| (&*a.name, a.state)).collect();
    assert_eq!(
        found,
        [("Nova", State::Ready), ("Puma", State::NeedsSignIn)]
    );

    // This one was removed here, and Steam has not been closed since.
    let removed = Account {
        id: id(1),
        removed_at: Some(pc.system.now()),
        ..Account::default()
    };
    let other = Account {
        id: id(9),
        ..Account::default()
    };
    let add = |accounts: &mut Accounts| accounts.of_mut("Steam").extend([removed, other]);
    pc.jobs.accounts.change(add).unwrap();
    let chosen = [("Steam".to_owned(), id(1))];
    let imported = import_these(&from_tcno, &pc, &chosen, &mut |_| {}).unwrap();
    let account = imported[0].result.as_ref().unwrap();
    assert_eq!((account.order, account.removed_at), (Some(0), None));
    let texts = [&account.id, &account.login, &account.name, &account.label];
    assert_eq!(texts, [&id(1), "nova", "Nova", ""]);
}
