//! The update with a made-up GitHub, on a made-up PC. `tests/update/` has the signed files.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use raswitcher::update::{Failed, Source, Step, Updates, Version, is_due, note, offered, remember};
use raswitcher_core::{
    error::{Error, Problem},
    os::{
        Clock,
        fake::{Call, Fake},
    },
    settings::Settings,
};
use time::Duration;

const LATEST: &str = "https://api.github.com/repos/Rockeyxx/rust-account-switcher/releases/latest";
const DOWNLOADS: &str =
    "https://github.com/Rockeyxx/rust-account-switcher/releases/download/v1.2.3";
const NAME: &str = "RASwitcher-1.2.3-setup.exe";

const INSTALLER: &[u8] = include_bytes!("update/installer");
const MAIN: &str = include_str!("update/main.pub");
const SPARE: &str = include_str!("update/spare.pub");
const BY_MAIN: &[u8] = include_bytes!("update/main.minisig");

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// The file of a release, as GitHub describes it.
fn file(name: &str, url: &str) -> String {
    format!(r#"{{"name": "{name}", "size": 1, "browser_download_url": "{url}"}}"#)
}

fn answer(tag: &str, files: &[String]) -> String {
    let files = files.join(", ");
    format!(r#"{{"tag_name": "{tag}", "name": "A release", "assets": [{files}]}}"#)
}

/// Both files of version 1.2.3.
fn both() -> [String; 2] {
    let signature = format!("{NAME}.minisig");
    [NAME, &signature].map(|name| file(name, &format!("{DOWNLOADS}/{name}")))
}

struct Pc {
    fake: Fake,
    folder: tempfile::TempDir,
    own: &'static str,
    keys: [&'static str; 2],
}

impl Pc {
    /// Version 1.2.2 runs, and GitHub has 1.2.3.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let pc = Self {
            fake: Fake::new(folder.path().join("pc")),
            folder,
            own: "1.2.2",
            keys: [MAIN, SPARE],
        };
        pc.fake.answer(LATEST, answer("v1.2.3", &both()));
        pc.offer(INSTALLER, BY_MAIN);
        pc
    }

    fn offer(&self, installer: &[u8], signature: &[u8]) {
        self.fake.answer(&format!("{DOWNLOADS}/{NAME}"), installer);
        let address = format!("{DOWNLOADS}/{NAME}.minisig");
        self.fake.answer(&address, signature);
    }

    /// The folder of the app.
    fn app(&self) -> PathBuf {
        self.folder.path().join("RASwitcher")
    }

    fn update_folder(&self) -> PathBuf {
        self.app().join("Update")
    }

    fn updates(&self) -> Updates<'_> {
        let source = Source::new(self.keys).unwrap();
        Updates::new(&self.fake, source, &self.app(), version(self.own))
    }

    fn install(&self) -> Result<Vec<Step>, Failed> {
        let mut steps = vec![];
        self.updates()
            .install(version("1.2.3"), |step| steps.push(step))?;
        Ok(steps)
    }

    /// The problem and the error of an update that was refused. Nothing was started then.
    fn refused(&self) -> (Problem, String) {
        let Failed { problem, error } = self.install().unwrap_err();
        assert_eq!(self.fake.started(), []);
        (problem, error.to_string())
    }

    fn not_genuine(&self, why: &str) {
        let refused = self.refused();
        assert_eq!(refused, (Problem::UpdateNotGenuine, why.into()));
        assert!(!self.update_folder().exists(), "it was written to the disk");
    }

    fn not_downloaded(&self) -> String {
        let (problem, error) = self.refused();
        assert_eq!(problem, Problem::UpdateNotDownloaded, "{error}");
        error
    }
}

/// A path without links, as it was started.
fn real(path: &Path) -> PathBuf {
    let path = path.canonicalize().unwrap();
    let text = path.to_str().unwrap();
    text.strip_prefix(r"\\?\").unwrap_or(text).into()
}

fn link(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(to, at).unwrap();
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.collect()
}

// Looking for a new version

#[test]
fn a_newer_version_is_found_with_one_request() {
    let pc = Pc::new();
    assert_eq!(pc.updates().look().unwrap(), Some(version("1.2.3")));
    assert_eq!(pc.fake.asked(), [LATEST]);
}

#[test]
fn only_a_higher_version_is_new() {
    for (own, new) in [
        ("1.2.2", true),
        ("1.2.3", false),
        ("1.2.4", false),
        ("1.10.0", false),
        ("1.1.9", true),
        ("0.9.9", true),
        ("2.0.0", false),
    ] {
        let pc = Pc { own, ..Pc::new() };
        assert_eq!(pc.updates().look().unwrap().is_some(), new, "{own}");
        if !new {
            assert_eq!(pc.not_downloaded(), "the offered version is gone", "{own}");
        }
    }
}

#[test]
fn ten_is_higher_than_nine() {
    let files = |number: &str| {
        let name = format!("RASwitcher-{number}-setup.exe");
        let signature = format!("{name}.minisig");
        [name, signature].map(|name| file(&name, "https://github.com/x"))
    };
    for (own, offered, new) in [("1.9.0", "1.10.0", true), ("1.10.0", "1.9.0", false)] {
        let pc = Pc { own, ..Pc::new() };
        let latest = answer(&format!("v{offered}"), &files(offered));
        pc.fake.answer(LATEST, latest);
        let found = pc.updates().look().unwrap();
        assert_eq!(found, new.then(|| version(offered)));
    }
}

#[test]
fn an_answer_that_does_not_fit_is_no_new_version() {
    let [installer, signature] = both();
    let two = |first: &str, second: &str| {
        let address = "https://github.com/x";
        answer("v1.2.3", &[file(first, address), file(second, address)])
    };
    let minisig = format!("{NAME}.minisig");
    for wrong in [
        // The tag
        answer("1.2.3", &both()),
        answer("v1.2.3-beta", &both()),
        answer("vv1.2.3", &both()),
        answer("V1.2.3", &both()),
        answer("v1.2.3 ", &both()),
        answer("release v1.2.3", &both()),
        answer("v1.2", &both()),
        answer("", &both()),
        // The files
        answer("v1.2.3", &[]),
        answer("v1.2.3", std::slice::from_ref(&installer)),
        answer("v1.2.3", std::slice::from_ref(&signature)),
        answer("v1.2.3", &[installer.clone(), signature.clone(), installer]),
        answer("v1.2.3", &[signature.clone(), both()[0].clone(), signature]),
        two("RASwitcher-1.2.4-setup.exe", &minisig),
        two("raswitcher-1.2.3-setup.exe", &minisig),
        two(NAME, "RASwitcher-1.2.4-setup.exe.minisig"),
        two(NAME, "RASwitcher-1.2.3-setup.exe.sig"),
        // No answer of this kind
        String::new(),
        "<html>Sign in to this Wi-Fi</html>".into(),
        "[]".into(),
        r#"{"message": "Not Found"}"#.into(),
        r#"{"tag_name": "v1.2.3"}"#.into(),
        r#"{"tag_name": 123, "assets": []}"#.into(),
        answer("v1.2.3", &[r#"{"name": "x"}"#.into()]),
        answer("v1.2.3", &both()).replacen('{', r#"{"tag_name": "v1.2.4", "#, 1),
        format!("{} x", answer("v1.2.3", &both())),
        // Longer than 1 MB
        answer("v1.2.3", &both()) + &" ".repeat(1 << 20),
    ] {
        let pc = Pc::new();
        pc.fake.answer(LATEST, wrong.clone());
        let wrong = &wrong[..wrong.len().min(300)];
        assert!(pc.updates().look().is_err(), "{wrong}");
        pc.not_downloaded();
        assert_eq!(pc.fake.asked(), [LATEST, LATEST], "{wrong}");
    }
}

#[test]
fn without_a_network_there_is_no_new_version() {
    let pc = Pc::new();
    let offline = Fake::new(pc.folder.path());
    let source = Source::new(pc.keys).unwrap();
    let updates = Updates::new(&offline, source, &pc.app(), version("1.2.2"));
    updates.look().unwrap_err();
    let failed = updates.install(version("1.2.3"), |_| ()).unwrap_err();
    assert_eq!(failed.problem, Problem::UpdateNotDownloaded);
}

#[test]
fn an_administrator_downloads_nothing() {
    let pc = Pc::new();
    pc.fake.set_rights(true, true);
    pc.updates().look().unwrap_err();
    pc.not_downloaded();
    assert!(pc.fake.asked().is_empty());
}

// Installing

#[test]
fn a_genuine_installer_is_started_and_runs_by_itself() {
    let by_spare = include_bytes!("update/spare.minisig");
    for signature in [BY_MAIN, by_spare] {
        let pc = Pc::new();
        pc.offer(INSTALLER, signature);
        let steps = pc.install().unwrap();
        let wanted = [
            Step::Downloading(version("1.2.3")),
            Step::Checking,
            Step::Installing,
        ];
        assert_eq!(steps, wanted);
        let started = pc.fake.started();
        assert_eq!(started.len(), 1);
        let path = pc.update_folder().join(NAME);
        assert_eq!(started[0].program, real(&path));
        let options = ["/VERYSILENT", "/SP-", "/NORESTART", "/UPDATE=1"];
        assert_eq!(started[0].args, options);
        assert_eq!(fs::read(path).unwrap(), INSTALLER);
    }
}

#[test]
fn either_place_of_a_key_is_good() {
    let pc = Pc {
        keys: [SPARE, MAIN],
        ..Pc::new()
    };
    pc.install().unwrap();
}

#[test]
fn a_file_that_the_project_has_not_signed_is_refused() {
    let unsigned = "not signed by the project";
    let pc = Pc {
        keys: [SPARE, SPARE],
        ..Pc::new()
    };
    pc.not_genuine(unsigned);

    let mut changed = INSTALLER.to_vec();
    changed[0] ^= 1;
    let longer = [INSTALLER, b"\n"].concat();
    for installer in [&changed[..], &longer, &INSTALLER[1..], b""] {
        let pc = Pc::new();
        pc.offer(installer, BY_MAIN);
        pc.not_genuine(unsigned);
    }

    let text = std::str::from_utf8(BY_MAIN).unwrap();
    let changed = text.replace("version:1.2.3", "version:1.2.4");
    for signature in [
        // Made with another key that calls itself the main one.
        &include_bytes!("update/stranger.minisig")[..],
        include_bytes!("update/outdated.minisig"),
        changed.as_bytes(),
    ] {
        let pc = Pc::new();
        pc.offer(INSTALLER, signature);
        pc.not_genuine(unsigned);
    }

    for signature in [&b""[..], b"\xff\xfe", b"Not Found", MAIN.as_bytes()] {
        let pc = Pc::new();
        pc.offer(INSTALLER, signature);
        pc.not_genuine("not a signature");
    }
}

/// All of these signatures are real, but none is for this version and this name.
#[test]
fn a_file_that_was_signed_for_something_else_is_refused() {
    for signature in [
        &include_bytes!("update/older.minisig")[..],
        include_bytes!("update/other-version.minisig"),
        include_bytes!("update/other-file.minisig"),
        include_bytes!("update/more-text.minisig"),
    ] {
        let pc = Pc::new();
        pc.offer(INSTALLER, signature);
        pc.not_genuine("signed for something else");
    }
}

#[test]
fn files_come_only_from_the_servers_of_github() {
    for (server, good) in [
        ("github.com", true),
        ("objects.githubusercontent.com", true),
        ("evil.example", false),
        ("github.com.evil.example", false),
        ("evil.example/github.com", false),
        ("evilgithubusercontent.com", false),
        ("api.github.com", false),
    ] {
        for wrong in [NAME.to_owned(), format!("{NAME}.minisig")] {
            let pc = Pc::new();
            let moved = format!("https://{server}/{wrong}");
            let good_place = format!("{DOWNLOADS}/{wrong}\"");
            let latest = answer("v1.2.3", &both());
            let latest = latest.replace(&good_place, &format!("{moved}\""));
            assert!(latest.contains(&moved));
            pc.fake.answer(LATEST, latest);
            let body = if wrong == NAME { INSTALLER } else { BY_MAIN };
            pc.fake.answer(&moved, body);
            if good {
                pc.install().unwrap();
            } else {
                assert_eq!(pc.not_downloaded(), "this server is not allowed");
            }
        }
    }
}

#[test]
fn a_file_that_is_missing_or_too_large_is_refused() {
    let pc = Pc::new();
    pc.offer(INSTALLER, &[b'x'; (64 << 10) + 1]);
    assert_eq!(pc.not_downloaded(), "the answer is too long");
    pc.offer(&vec![0; (64 << 20) + 1], BY_MAIN);
    assert_eq!(pc.not_downloaded(), "the answer is too long");

    let away = answer("v1.2.3", &both()).replace("/v1.2.3/", "/gone/");
    pc.fake.answer(LATEST, away);
    pc.not_downloaded();
}

#[test]
fn a_release_that_was_withdrawn_is_not_installed_and_a_newer_one_is() {
    let pc = Pc::new();
    pc.fake.answer(LATEST, answer("v1.2.2", &[]));
    pc.not_downloaded();

    // 1.2.3 is newer than the running version, but the button has said 1.2.4.
    let pc = Pc::new();
    let failed = pc.updates().install(version("1.2.4"), |_| ()).unwrap_err();
    assert_eq!(failed.problem, Problem::UpdateNotDownloaded);
    assert_eq!(pc.fake.started(), []);

    let mut steps = vec![];
    let button = version("1.2.2");
    let pc = Pc { own: "1.2.1", ..pc };
    pc.updates()
        .install(button, |step| steps.push(step))
        .unwrap();
    let wanted = [button, version("1.2.3")].map(Step::Downloading);
    assert_eq!(steps[..2], wanted);
}

/// Such as a full disk. Here a file is in the place of the app's folder.
#[test]
fn an_installer_that_cannot_be_written_is_not_started() {
    let pc = Pc::new();
    fs::write(pc.app(), b"").unwrap();
    pc.not_downloaded();
}

#[test]
fn an_installer_that_does_not_start_can_be_tried_again() {
    let pc = Pc::new();
    pc.fake.fail(Call::Start, 1, 5);
    pc.not_downloaded();
    pc.install().unwrap();
}

/// What another program can do with the installer while it starts, and afterwards.
#[test]
fn nobody_can_change_the_installer_before_it_runs() {
    let pc = Pc::new();
    let path = pc.update_folder().join(NAME);
    let tried = Arc::new(Mutex::new(false));
    let attack = {
        let (path, tried) = (path.clone(), tried.clone());
        move |_: &Fake| {
            assert_eq!(fs::read(&path).unwrap(), INSTALLER);
            assert_eq!(names_in(path.parent().unwrap()), [NAME]);
            #[cfg(windows)]
            cannot_be_changed(&path);
            *tried.lock().unwrap() = true;
            Ok(())
        }
    };
    pc.fake.before(Call::Start, attack);
    // A library that Windows would load together with the installer.
    fs::create_dir_all(pc.update_folder()).unwrap();
    fs::write(pc.update_folder().join("version.dll"), b"").unwrap();
    pc.install().unwrap();
    assert!(*tried.lock().unwrap());
    #[cfg(windows)]
    cannot_be_changed(&path);
}

#[cfg(windows)]
fn cannot_be_changed(path: &Path) {
    let other = path.with_extension("other");
    let folder = path.parent().unwrap();
    fs::write(path, b"evil").unwrap_err();
    fs::remove_file(path).unwrap_err();
    fs::rename(path, &other).unwrap_err();
    fs::write(&other, b"evil").unwrap();
    fs::rename(&other, path).unwrap_err();
    fs::remove_file(&other).unwrap();
    if !on_wine() {
        // Wine leaves this to Linux, which allows it.
        fs::rename(folder, folder.with_extension("other")).unwrap_err();
    }
    assert_eq!(fs::read(path).unwrap(), INSTALLER);
}

#[cfg(windows)]
fn on_wine() -> bool {
    use raswitcher_core::os::{Hive, Key, Registry, windows::Windows};
    let key = Key::new(Hive::CurrentUser, r"Software\Wine");
    Windows.values(&key).unwrap().is_some()
}

/// The path that is started leads to the checked file, whatever happens to a link above it.
#[test]
fn the_installer_is_started_by_its_real_path() {
    let pc = Pc::new();
    let elsewhere = pc.folder.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    link(&elsewhere, &pc.app());
    pc.install().unwrap();
    let wanted = real(&elsewhere).join("Update").join(NAME);
    assert_eq!(pc.fake.started()[0].program, wanted);
}

// The folder

#[test]
fn only_what_is_in_the_folder_is_removed() {
    let pc = Pc::new();
    let elsewhere = pc.folder.path().join("elsewhere");
    let is_there = |path: &Path| fs::symlink_metadata(path).is_ok();
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("file"), b"").unwrap();
    fs::create_dir_all(pc.update_folder().join("folder")).unwrap();
    fs::write(pc.update_folder().join("folder/old.exe"), b"").unwrap();
    fs::write(pc.app().join("accounts.json"), b"").unwrap();
    link(&elsewhere, &pc.update_folder().join("link"));

    pc.updates().empty_folder().unwrap();
    assert!(!is_there(&pc.update_folder()));
    assert_eq!(names_in(&pc.app()), ["accounts.json"]);
    assert_eq!(names_in(&elsewhere), ["file"]);
    // There is nothing at most starts.
    pc.updates().empty_folder().unwrap();

    link(&elsewhere, &pc.update_folder());
    pc.install().unwrap();
    assert_eq!(names_in(&elsewhere), ["file"]);
    let wanted = real(&pc.app()).join("Update").join(NAME);
    assert_eq!(pc.fake.started()[0].program, wanted);
}

// What the settings keep

#[test]
fn a_new_version_is_looked_for_at_most_once_a_day() {
    let now = Fake::new("").now();
    let due = |last| {
        let settings = Settings {
            last_update_check: last,
            ..Settings::default()
        };
        is_due(&settings, now)
    };
    assert!(due(None));
    assert!(!due(Some(now)));
    assert!(!due(Some(now - Duration::HOUR)));
    assert!(!due(Some(now - Duration::DAY + Duration::SECOND)));
    assert!(due(Some(now - Duration::DAY)));
    // The clock was wrong at the last check, or it is now.
    assert!(due(Some(now + Duration::SECOND)));
    assert!(due(Some(now + 900 * Duration::DAY)));
}

#[test]
fn every_look_counts_for_the_day_and_a_failed_one_forgets_nothing() {
    let now = Fake::new("").now();
    let own = version("1.2.2");
    let mut settings = Settings::default();
    assert_eq!(offered(&settings, own), None);

    remember(&mut settings, now, &Ok(Some(version("1.2.3"))));
    assert!(!is_due(&settings, now));
    assert_eq!(offered(&settings, own), Some(version("1.2.3")));

    let later = now + Duration::DAY;
    assert!(is_due(&settings, later));
    remember(&mut settings, later, &Err(Error::unexpected("no network")));
    assert!(!is_due(&settings, later));
    assert_eq!(offered(&settings, own), Some(version("1.2.3")));
    // It is installed by now, or it was damaged on the disk.
    assert_eq!(offered(&settings, version("1.2.3")), None);
    settings.update_version = Some("the newest one".into());
    assert_eq!(offered(&settings, own), None);

    settings.update_version = Some("1.2.3".into());
    remember(&mut settings, later, &Ok(None));
    assert_eq!(offered(&settings, own), None);
}

#[test]
fn the_first_start_after_an_update_says_so_once() {
    let mut settings = Settings::default();
    assert_eq!(note(&mut settings, version("1.9.0")), None);
    assert_eq!(note(&mut settings, version("1.9.0")), None);
    let text = note(&mut settings, version("1.10.0"));
    assert_eq!(text.unwrap(), "RASwitcher is now version 1.10.0.");
    assert_eq!(note(&mut settings, version("1.10.0")), None);
    // The user has installed an older version again.
    assert_eq!(note(&mut settings, version("1.9.0")), None);
}

// Where updates come from

#[test]
fn a_key_that_cannot_be_read_is_an_error() {
    for keys in [[MAIN, ""], ["", SPARE], [MAIN, "comment\nRWxxx"]] {
        assert!(Source::new(keys).is_err());
    }
}

#[cfg(feature = "demo")]
#[test]
fn a_demo_build_can_take_updates_from_this_pc() {
    const HERE: &str = "https://127.0.0.1/latest";
    let pc = || Pc {
        keys: [SPARE, SPARE],
        ..Pc::new()
    };
    let install = |pc: &Pc| {
        let source = Source::new(pc.keys)?.with_variables(&pc.fake)?;
        let updates = Updates::new(&pc.fake, source, &pc.app(), version("1.2.2"));
        let installed = updates.install(version("1.2.3"), |_| ());
        installed.map_err(|failed| failed.error)
    };
    let error = |pc: &Pc| install(pc).unwrap_err().to_string();
    let main = MAIN.lines().nth(1).unwrap();

    let with_key = pc();
    assert_eq!(error(&with_key), "not signed by the project");
    with_key.fake.set_variable("RASWITCHER_UPDATE_KEY", main);
    install(&with_key).unwrap();

    let with_both = pc();
    let set = |name, value| with_both.fake.set_variable(name, value);
    set("RASWITCHER_UPDATE_KEY", main);
    set("RASWITCHER_UPDATE_URL", HERE);
    let at_github = answer("v1.2.3", &both());
    with_both.fake.answer(HERE, at_github.clone());
    // The files have to come from this PC as well.
    assert_eq!(error(&with_both), "this server is not allowed");
    let on_this_pc = |text: &str| text.replace("https://github.com/", "https://127.0.0.1/");
    with_both.fake.answer(HERE, on_this_pc(&at_github));
    for (name, body) in [(NAME, INSTALLER), (&format!("{NAME}.minisig"), BY_MAIN)] {
        let address = on_this_pc(&format!("{DOWNLOADS}/{name}"));
        with_both.fake.answer(&address, body);
    }
    install(&with_both).unwrap();
    let asked = with_both.fake.asked();
    assert!(
        asked
            .iter()
            .all(|url| url.starts_with("https://127.0.0.1/"))
    );

    set("RASWITCHER_UPDATE_KEY", "no key");
    assert_eq!(error(&with_both), "a key for updates cannot be read");
}
