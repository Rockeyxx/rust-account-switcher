//! `settings.json` and `accounts.json` on the disk: damaged, from a newer version, and the stats.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use raswitcher_core::accounts::Accounts;
use raswitcher_core::error::{Error, Problem, Result};
use raswitcher_core::launcher::Known;
use raswitcher_core::settings::{DataFile, OnClose, Renew, Settings};
use time::OffsetDateTime;
use time::macros::datetime;

const NOW: OffsetDateTime = datetime!(2026-12-22 06:00 UTC);
const RIOT: &str = "Riot Games";

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn settings(&self) -> DataFile<Settings> {
        DataFile::new(self.0.path(), "settings")
    }

    fn accounts(&self) -> DataFile<Accounts> {
        DataFile::new(self.0.path(), "accounts")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
    }
}

fn add(accounts: &mut Accounts, id: &str) {
    let known = Known {
        id: id.into(),
        name: format!("Name {id}"),
        ..Known::default()
    };
    accounts.login_saved(RIOT, &known, id);
}

fn ids(accounts: &Accounts) -> Vec<&str> {
    accounts.of(RIOT).iter().map(|a| &*a.id).collect()
}

fn from_newer_version<T: std::fmt::Debug>(result: Result<T>) -> bool {
    matches!(result, Err(Error::Problem(Problem::DataFromNewerVersion)))
}

#[test]
fn without_a_file_the_defaults_count_and_nothing_is_written() {
    let folder = Folder::new();
    let settings = folder.settings().read().unwrap();
    assert!(settings.warn && settings.stats);
    assert_eq!(settings.warn_days, 20);
    assert_eq!(settings.renew, Renew::Off);
    assert_eq!(settings.on_close, OnClose::Icon);
    assert_eq!(folder.accounts().read().unwrap(), Accounts::default());
    assert!(!folder.path("settings.json").exists());
}

#[test]
fn the_files_look_like_the_design_says() {
    let folder = Folder::new();
    folder
        .settings()
        .change(|s| {
            s.renew = Renew::Away;
            s.stats_since = Some(NOW);
            s.launchers.entry(RIOT.into()).or_default().shown = true;
        })
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&folder.text("settings.json")).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["renew"], "away");
    assert_eq!(json["on_close"], "icon");
    assert_eq!(json["stats_since"], "2026-12-22T06:00:00Z");
    assert_eq!(json["launchers"][RIOT]["shown"], true);

    folder.accounts().change(|a| add(a, "1")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&folder.text("accounts.json")).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["launchers"][RIOT]["switches"], 0);
    assert_eq!(json["launchers"][RIOT]["accounts"][0]["id"], "1");
}

#[test]
fn a_damaged_file_is_replaced_by_the_last_good_copy() {
    for damage in [
        "",
        "{",
        "[]",
        "{}",
        r#"{"version": 1, "launchers": 5}"#,
        r#"{"version": "1"}"#,
        "\0\0\0\0",
    ] {
        let folder = Folder::new();
        let file = folder.accounts();
        file.change(|a| add(a, "1")).unwrap();
        file.change(|a| add(a, "2")).unwrap();
        folder.write("accounts.json", damage);
        assert_eq!(ids(&file.read().unwrap()), ["1"], "{damage:?}");

        // The next change goes on from the good copy, which stays as it is.
        let good = folder.text("accounts.last.json");
        file.change(|a| add(a, "3")).unwrap();
        assert_eq!(ids(&file.read().unwrap()), ["1", "3"], "{damage:?}");
        assert_eq!(folder.text("accounts.last.json"), good);
    }
}

#[test]
fn a_missing_file_is_replaced_by_the_last_good_copy() {
    let folder = Folder::new();
    let file = folder.settings();
    file.change(|s| s.warn_days = 30).unwrap();
    file.change(|s| s.warn_days = 40).unwrap();
    fs::remove_file(folder.path("settings.json")).unwrap();
    assert_eq!(file.read().unwrap().warn_days, 30);
}

#[test]
fn if_both_are_damaged_the_app_starts_empty() {
    let folder = Folder::new();
    folder.write("settings.json", "{");
    folder.write("settings.last.json", "{");
    assert_eq!(folder.settings().read().unwrap(), Settings::default());
    // The next change starts anew, but what was there can still be repaired.
    folder.settings().change(|s| s.warn_days = 30).unwrap();
    assert_eq!(folder.text("settings.damaged.json"), "{");
}

#[test]
fn a_list_is_lost_only_if_it_is_damaged_and_has_no_good_copy() {
    let good = r#"{"version": 1, "launchers": {}}"#;
    let newer = r#"{"version": 2}"#;
    let damaged = "{";
    for (file, last, lost) in [
        (None, None, false),
        (Some(good), None, false),
        (Some(good), Some(damaged), false),
        (Some(newer), Some(damaged), false),
        (Some(damaged), Some(good), false),
        (Some(damaged), Some(newer), false),
        (None, Some(good), false),
        (Some(damaged), None, true),
        (Some(damaged), Some(damaged), true),
        (None, Some(damaged), true),
    ] {
        let folder = Folder::new();
        for (name, text) in [("accounts.json", file), ("accounts.last.json", last)] {
            if let Some(text) = text {
                folder.write(name, text);
            }
        }
        let list = folder.accounts();
        assert_eq!(list.is_lost().unwrap(), lost, "{file:?}, {last:?}");
        if lost {
            list.change(|a| add(a, "1")).unwrap();
            assert!(!list.is_lost().unwrap(), "{file:?}, {last:?}");
        }
    }
}

#[test]
fn a_file_from_a_newer_version_is_never_touched() {
    let newer = r#"{"version": 2, "warn": {"steam": true}}"#;
    for name in ["settings", "accounts"] {
        let folder = Folder::new();
        folder.write(&format!("{name}.json"), newer);
        folder.write(&format!("{name}.last.json"), r#"{"version": 1}"#);
        if name == "settings" {
            assert!(from_newer_version(folder.settings().read()));
            assert!(from_newer_version(
                folder.settings().change(|s| s.warn = false)
            ));
        } else {
            assert!(from_newer_version(folder.accounts().read()));
            assert!(from_newer_version(
                folder.accounts().change(|a| add(a, "1"))
            ));
        }
        assert_eq!(folder.text(&format!("{name}.json")), newer);
        assert_eq!(
            folder.text(&format!("{name}.last.json")),
            r#"{"version": 1}"#
        );
    }
}

#[test]
fn a_file_that_cannot_be_read_is_not_taken_for_a_damaged_one() {
    let folder = Folder::new();
    folder.settings().change(|s| s.warn_days = 30).unwrap();
    folder.settings().change(|s| s.warn_days = 40).unwrap();
    // A folder in its place fails like a file without the rights to read it.
    fs::remove_file(folder.path("settings.json")).unwrap();
    fs::create_dir(folder.path("settings.json")).unwrap();
    assert!(matches!(
        folder.settings().read(),
        Err(Error::System { .. })
    ));
    assert!(folder.settings().change(|s| s.warn = false).is_err());
}

#[test]
fn a_change_from_two_threads_loses_nothing() {
    let folder = Folder::new();
    let file = folder.accounts();
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let file = &file;
            scope.spawn(move || {
                for n in 0..10 {
                    file.change(|a| add(a, &format!("{thread}-{n}"))).unwrap();
                }
            });
        }
    });
    assert_eq!(file.read().unwrap().of(RIOT).len(), 40);
}

#[test]
fn a_label_stays_with_the_account() {
    let folder = Folder::new();
    let file = folder.accounts();
    file.change(|a| add(a, "1")).unwrap();
    file.change(|a| a.set_label(RIOT, "1", "  Main ")).unwrap();
    let account = file.read().unwrap().find(RIOT, "1").unwrap().clone();
    assert_eq!((account.shown_name(), &*account.name), ("Main", "Name 1"));
    // The user signs in again.
    file.change(|a| add(a, "1")).unwrap();
    let account = file.read().unwrap().find(RIOT, "1").unwrap().clone();
    assert_eq!(account.label, "Main");
    // An empty label brings the launcher's own name back.
    file.change(|a| a.set_label(RIOT, "1", " ")).unwrap();
    let account = file.read().unwrap().find(RIOT, "1").unwrap().clone();
    assert_eq!(account.shown_name(), "Name 1");
}

#[test]
fn only_a_confirmed_switch_counts() {
    let mut accounts = Accounts::default();
    add(&mut accounts, "1");
    add(&mut accounts, "2");
    let seconds = |s| Some(Duration::from_secs(s));
    accounts.switched(RIOT, "1", NOW, seconds(10));
    accounts.switched(RIOT, "2", NOW, seconds(13));
    // Not confirmed, or the stats are turned off.
    accounts.switched(RIOT, "2", NOW + Duration::from_secs(60), None);

    let (_, saved) = accounts.launchers().next().unwrap();
    assert_eq!(saved.switches, 2);
    assert_eq!(saved.average(), Some(Duration::from_millis(11_500)));
    let second = accounts.find(RIOT, "2").unwrap();
    assert_eq!(second.uses, 1);
    assert_eq!(second.last_used, Some(NOW + Duration::from_secs(60)));

    // The switches of a removed account stay in the total.
    accounts.remove(RIOT, "2");
    assert_eq!(accounts.launchers().next().unwrap().1.switches, 2);

    accounts.clear_stats();
    let (_, saved) = accounts.launchers().next().unwrap();
    assert_eq!((saved.switches, saved.average()), (0, None));
    let first = accounts.find(RIOT, "1").unwrap();
    assert_eq!((first.uses, first.last_used), (0, Some(NOW)));
    // The old time does not count for new switches either.
    accounts.switched(RIOT, "1", NOW, seconds(4));
    let (_, saved) = accounts.launchers().next().unwrap();
    assert_eq!(saved.average(), Some(Duration::from_secs(4)));
}
