//! The system layer on Windows, with a program and with registry keys that the tests make
//! themselves. Their names begin with `RASwitcher-test`, and they are gone afterwards.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use raswitcher_core::error::{Cause, Error};
use raswitcher_core::fsutil;
use raswitcher_core::os::windows::{Windows, wait_for_end};
use raswitcher_core::os::{
    Clock, Close, CloseMethod, Folder, Folders, Hive, Key, Owner, Programs, Registry, Session,
    Start, Value, running,
};
use time::macros::datetime;

const SECOND: Duration = Duration::from_secs(1);

/// Wine does some things in another way than Windows. The tests that need them stop here.
fn on_wine() -> bool {
    let key = Key::new(Hive::CurrentUser, r"Software\Wine");
    Windows.values(&key).unwrap().is_some()
}

fn new_name() -> String {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    format!("RASwitcher-test-{}-{number}", std::process::id())
}

/// A folder with copies of the dummy launcher. Dropping it ends them.
struct Stage {
    folder: tempfile::TempDir,
    programs: Vec<String>,
}

impl Stage {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            programs: Vec::new(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// A copy with a new name.
    fn program(&mut self) -> PathBuf {
        let name = format!("{}.exe", new_name());
        self.copy_to(&name)
    }

    fn copy_to(&mut self, place: &str) -> PathBuf {
        // Cargo builds the examples next to the tests, together with them.
        let tests = std::env::current_exe().unwrap();
        let mut folders = tests.ancestors();
        let dummy = folders.find_map(|folder| {
            let dummy = folder.join("examples").join("dummy_launcher.exe");
            dummy.is_file().then_some(dummy)
        });
        let dummy = dummy.expect("build it first: cargo build --example dummy_launcher");
        let program = self.path(place);
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::copy(dummy, &program).unwrap();
        self.programs.push(name_of(&program));
        program
    }

    /// Starts it and waits until it runs. Returns its ID.
    fn run(&self, program: &Path, args: &[&str]) -> u32 {
        let report = self.report(program);
        fs::create_dir_all(&report).unwrap();
        let _ = fs::remove_file(report.join("ready"));
        let mut all = vec!["--report", report.to_str().unwrap()];
        all.extend(args);
        Windows.start(&start(program, &all)).unwrap();
        let ready = report.join("ready");
        assert!(within(20 * SECOND, || ready.is_file()), "it did not start");
        // The file is there a moment before its content.
        let mut id = None;
        within(SECOND, || {
            id = fs::read_to_string(&ready).unwrap().parse().ok();
            id.is_some()
        });
        id.unwrap()
    }

    fn report(&self, program: &Path) -> PathBuf {
        self.path(&format!("{}-report", name_of(program)))
    }

    fn reported(&self, program: &Path, what: &str) -> String {
        fs::read_to_string(self.report(program).join(what)).unwrap()
    }

    fn closed_by_itself(&self, program: &Path) -> bool {
        self.report(program).join("closed").exists()
    }

    fn close(&self, program: &Path, method: CloseMethod) -> Duration {
        let begin = Instant::now();
        Windows.close(&self.closing(program, method)).unwrap();
        begin.elapsed()
    }

    fn closing(&self, program: &Path, method: CloseMethod) -> Close {
        Close {
            names: vec![name_of(program)],
            folder: program.parent().unwrap().into(),
            method,
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Each name was made for this test, or its file is in the folder of this test.
        for name in &self.programs {
            let _ = Windows.close(&Close {
                names: vec![name.clone()],
                folder: self.path("any"),
                method: CloseMethod::End,
            });
        }
    }
}

fn name_of(program: &Path) -> String {
    program.file_name().unwrap().to_str().unwrap().into()
}

fn start(program: &Path, args: &[&str]) -> Start {
    Start {
        program: program.into(),
        args: args.iter().map(|arg| (*arg).into()).collect(),
        hidden: false,
    }
}

fn within(time: Duration, mut happened: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + time;
    while Instant::now() < end {
        if happened() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    happened()
}

fn runs(program: &Path) -> bool {
    let name = name_of(program);
    let all = Windows.programs().unwrap();
    all.iter().any(|p| p.name.eq_ignore_ascii_case(&name))
}

const ASK: CloseMethod = CloseMethod::Ask { quit: None };

// Programs

#[test]
fn a_program_gets_its_arguments_and_its_own_folder() {
    let mut stage = Stage::new();
    let program = stage.program();
    let args = [
        "two words",
        "",
        r"C:\with space\",
        r#"a "quote""#,
        "%PATH%",
        "ünï",
    ];
    stage.run(&program, &args);
    let reported = stage.reported(&program, "args");
    let reported: Vec<&str> = reported.split('\n').skip(2).collect();
    assert_eq!(reported, args);
    let folder = PathBuf::from(stage.reported(&program, "folder"));
    let expected = program.parent().unwrap();
    assert_eq!(
        folder.canonicalize().unwrap(),
        expected.canonicalize().unwrap()
    );
    let elevated = stage.reported(&program, "elevated") == "true";
    assert!(Windows.is_elevated() || !elevated);
}

#[test]
fn a_program_that_is_not_there_does_not_start() {
    let stage = Stage::new();
    let error = Windows
        .start(&start(&stage.path("no.exe"), &[]))
        .unwrap_err();
    assert_eq!(error.cause(), Some(Cause::NotFound));
    let error = Windows
        .start(&start(Path::new("cmd.exe"), &[]))
        .unwrap_err();
    assert!(matches!(error, Error::Unexpected(_)));
}

#[test]
fn a_running_program_is_listed_with_what_windows_knows() {
    let mut stage = Stage::new();
    let program = stage.program();
    let id = stage.run(&program, &["--window", "RASwitcher-test title"]);
    let all = Windows.programs().unwrap();
    let listed = all.iter().find(|p| p.id == id).unwrap();
    assert_eq!(listed.name, name_of(&program));
    assert_eq!(listed.owner, Owner::User);
    let file = Windows.program_file(id).unwrap();
    assert_eq!(
        file.canonicalize().unwrap(),
        program.canonicalize().unwrap()
    );
    assert_eq!(
        Windows.window_title(id).as_deref(),
        Some("RASwitcher-test title")
    );
    assert!(!Windows.needs_administrator_to_end(id));
    let found = running(
        &Windows,
        &[name_of(&program).to_uppercase()],
        stage.folder.path(),
    );
    assert_eq!(found.unwrap().len(), 1);

    stage.close(&program, CloseMethod::End);
    assert_eq!(Windows.program_file(id), None);
    assert_eq!(Windows.window_title(id), None);
}

#[test]
fn a_hidden_window_has_no_title() {
    let mut stage = Stage::new();
    let program = stage.program();
    let id = stage.run(&program, &["--tray"]);
    assert_eq!(Windows.window_title(id), None);
}

#[test]
fn services_belong_to_the_system() {
    if on_wine() {
        return; // There, everything runs in one session.
    }
    let all = Windows.programs().unwrap();
    let services = all
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("services.exe"));
    let services = services.unwrap();
    let own = all.iter().find(|p| p.id == std::process::id()).unwrap();
    assert_eq!(own.owner, Owner::User);
    // In session 0 the app cannot tell itself from a service.
    if Windows.window_title(services.id).is_none() && services.owner != Owner::User {
        assert_eq!(services.owner, Owner::System);
    }
    assert!(Windows.is_elevated() || Windows.needs_administrator_to_end(services.id));
}

#[test]
fn a_launcher_that_is_asked_closes_by_itself() {
    let mut stage = Stage::new();
    for look in [["--window", "RASwitcher-test"], ["--tray", "x"]] {
        let program = stage.program();
        let mut args = look.to_vec();
        args.extend(["--close", "1000"]);
        stage.run(&program, &args);
        let time = stage.close(&program, ASK);
        assert!(stage.closed_by_itself(&program), "{look:?}");
        assert!(!runs(&program));
        assert!((SECOND..5 * SECOND).contains(&time), "{time:?}");
    }
}

#[test]
fn a_launcher_that_does_not_close_is_ended_after_5_seconds() {
    let mut stage = Stage::new();
    let program = stage.program();
    stage.run(
        &program,
        &["--window", "RASwitcher-test", "--close", "never"],
    );
    let time = stage.close(&program, ASK);
    assert!(!runs(&program));
    assert!(!stage.closed_by_itself(&program));
    assert!((5 * SECOND..10 * SECOND).contains(&time), "{time:?}");
}

#[test]
fn a_program_without_a_window_is_ended_at_once() {
    let mut stage = Stage::new();
    let program = stage.program();
    stage.run(&program, &[]);
    let time = stage.close(&program, ASK);
    assert!(!runs(&program));
    assert!(time < 4 * SECOND, "{time:?}");
}

#[test]
fn the_quit_command_of_the_launcher_comes_first() {
    let mut stage = Stage::new();
    let program = stage.program();
    let file = stage.path("quit");
    let file = file.to_str().unwrap();
    stage.run(&program, &["--quits-for", file]);
    let quit = Some(start(&program, &["--make", file]));
    stage.close(&program, CloseMethod::Ask { quit });
    assert!(stage.closed_by_itself(&program));
    assert!(!runs(&program));
}

#[test]
fn a_quit_command_that_is_missing_does_not_matter() {
    let mut stage = Stage::new();
    let program = stage.program();
    stage.run(&program, &["--window", "RASwitcher-test"]);
    let quit = Some(start(&stage.path("no.exe"), &[]));
    stage.close(&program, CloseMethod::Ask { quit });
    assert!(stage.closed_by_itself(&program));
}

#[test]
fn what_the_launcher_has_started_ends_with_it() {
    let mut stage = Stage::new();
    let [launcher, game, other] = [stage.program(), stage.program(), stage.program()];
    stage.run(&other, &[]);
    for method in [CloseMethod::End, ASK] {
        let game = game.to_str().unwrap();
        stage.run(&launcher, &["--window", "RASwitcher-test", "--child", game]);
        assert!(runs(Path::new(game)));
        stage.close(&launcher, method);
        assert!(!runs(&launcher));
        assert!(!runs(Path::new(game)));
        assert!(runs(&other));
    }
}

#[test]
fn a_general_name_counts_only_next_to_the_launcher() {
    let mut stage = Stage::new();
    let folder = new_name();
    let ours = stage.copy_to(&format!(r"{folder}\Shared\Client.exe"));
    let other = stage.copy_to(r"Other\Client.exe");
    let [our_id, other_id] = [stage.run(&ours, &[]), stage.run(&other, &[])];
    Windows
        .close(&Close {
            names: vec!["Client.exe".into()],
            folder: stage.path(&folder).join("Launcher"),
            method: CloseMethod::End,
        })
        .unwrap();
    assert_eq!(Windows.program_file(our_id), None);
    assert!(Windows.program_file(other_id).is_some());
}

#[test]
fn closing_a_launcher_that_does_not_run_is_no_error() {
    let mut stage = Stage::new();
    let program = stage.program();
    for method in [CloseMethod::End, ASK] {
        assert!(stage.close(&program, method) < 2 * SECOND);
    }
}

#[test]
fn the_app_itself_is_never_ended() {
    let mut stage = Stage::new();
    let program = stage.program();
    let own = std::env::current_exe().unwrap();
    stage.run(&program, &[]);
    Windows
        .close(&stage.closing(&own, CloseMethod::End))
        .unwrap();
    assert!(runs(&own));
}

#[test]
fn the_new_copy_waits_for_the_old_one() {
    let mut stage = Stage::new();
    let program = stage.program();
    // To the app, a program with another name is a new one that got the ID of the old copy.
    let id = stage.run(&program, &[]);
    assert!(wait_for_end(id, 20 * SECOND).unwrap());

    let own = std::env::current_exe().unwrap();
    let copy = stage.path(&name_of(&own));
    fs::copy(&own, &copy).unwrap();
    let mut old = Command::new(copy)
        .arg("sleep")
        .arg("--ignored")
        .spawn()
        .unwrap();
    assert!(!wait_for_end(old.id(), SECOND / 2).unwrap());
    old.wait().unwrap();
    assert!(wait_for_end(old.id(), SECOND).unwrap());
}

/// Not a test: `the_new_copy_waits_for_the_old_one` starts this in a copy of the test program.
#[test]
#[ignore = "another test starts it"]
fn sleep() {
    std::thread::sleep(3 * SECOND);
}

// Registry

/// A key that is deleted at the end.
struct TestKey(Key);

impl TestKey {
    fn new() -> Self {
        Self(Key::new(
            Hive::CurrentUser,
            format!(r"Software\{}", new_name()),
        ))
    }

    fn below(&self, name: &str) -> Key {
        Key::new(self.0.hive, format!(r"{}\{name}", self.0.path))
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        let _ = Windows.delete_key(&self.0);
    }
}

#[test]
fn every_registry_value_comes_back_as_it_was() {
    let key = TestKey::new();
    let other = |kind, data: &[u8]| Value::Other {
        kind,
        data: data.into(),
    };
    let values = [
        ("", Value::Text("the default value".into())),
        ("text", Value::Text("coyote ünï 🦊".into())),
        ("empty text", Value::Text(String::new())),
        ("expand", Value::ExpandText("%AppData%\\x".into())),
        (
            "texts",
            Value::Texts(vec!["one".into(), String::new(), "two".into()]),
        ),
        ("no texts", Value::Texts(vec![])),
        ("binary", Value::Binary(vec![0, 1, 255])),
        ("empty binary", Value::Binary(vec![])),
        ("large", Value::Binary(vec![7; 100_000])),
        ("dword", Value::Dword(u32::MAX)),
        ("qword", Value::Qword(u64::MAX)),
        ("text without a zero", other(1, &[97, 0, 98, 0])),
        ("text of an odd length", other(1, &[97, 0, 98])),
        ("text without data", other(1, &[])),
        ("short number", other(4, &[1])),
        ("none", other(0, &[1, 2])),
        ("own type", other(0xffff_0011, &[1, 2, 3])),
    ];
    for (name, value) in &values {
        Windows.set_value(&key.0, name, value).unwrap();
        let back = Windows.value(&key.0, name).unwrap();
        assert_eq!(back.as_ref(), Some(value), "{name}");
    }
    let mut all = Windows.values(&key.0).unwrap().unwrap();
    let mut expected: Vec<_> = values.map(|(name, value)| (name.to_string(), value)).into();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(all, expected);
}

#[test]
fn a_text_is_the_same_for_other_programs() {
    let key = TestKey::new();
    let value = Value::ExpandText("%SystemRoot%".into());
    Windows.set_value(&key.0, "expand", &value).unwrap();
    let path = format!(r"HKCU\{}", key.0.path);
    let answer = Command::new("reg")
        .args(["query", &path, "/v", "expand"])
        .output();
    let answer = String::from_utf8_lossy(&answer.unwrap().stdout).into_owned();
    let words: Vec<&str> = answer.split_whitespace().collect();
    assert!(
        words.ends_with(&["expand", "REG_EXPAND_SZ", "%SystemRoot%"]),
        "{answer}"
    );
}

#[test]
fn a_missing_key_or_value_is_no_error() {
    let key = TestKey::new();
    let none: Vec<String> = Vec::new();
    assert_eq!(Windows.value(&key.0, "x").unwrap(), None);
    assert_eq!(Windows.values(&key.0).unwrap(), None);
    assert_eq!(Windows.keys_below(&key.0).unwrap(), none);
    Windows.delete_value(&key.0, "x").unwrap();
    Windows.delete_key(&key.0).unwrap();

    Windows.set_value(&key.0, "y", &Value::Dword(1)).unwrap();
    assert_eq!(Windows.value(&key.0, "x").unwrap(), None);
    Windows.delete_value(&key.0, "x").unwrap();
    Windows.delete_value(&key.0, "Y").unwrap();
    assert_eq!(Windows.values(&key.0).unwrap(), Some(vec![]));
}

#[test]
fn a_key_is_deleted_with_everything_below_and_nothing_else() {
    let key = TestKey::new();
    let one = Value::Dword(1);
    for name in ["Login", r"Login\Deep", r"Login\Deep\Deeper", "Login2"] {
        Windows.set_value(&key.below(name), "value", &one).unwrap();
    }
    let mut below = Windows.keys_below(&key.0).unwrap();
    below.sort();
    assert_eq!(below, ["Login", "Login2"]);
    Windows.delete_key(&key.below("LOGIN")).unwrap();
    assert_eq!(Windows.keys_below(&key.0).unwrap(), ["Login2"]);
    assert_eq!(
        Windows.value(&key.below("Login2"), "value").unwrap(),
        Some(one)
    );
    // Not below another key, so it could be one like `Software`.
    let large = Key::new(Hive::CurrentUser, new_name());
    assert!(Windows.delete_key(&large).is_err());
}

#[test]
fn a_key_that_nobody_may_read_is_an_error_and_not_missing() {
    if on_wine() {
        return; // There, everybody may read it.
    }
    let key = Key::new(Hive::LocalMachine, r"SAM\SAM");
    let error = Windows.values(&key).unwrap_err();
    assert_eq!(error.cause(), Some(Cause::AccessDenied));
}

// Files, folders, user and time

#[test]
fn a_file_that_another_program_keeps_open_is_locked() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = tempfile::tempdir().unwrap();
    let [file, copy] = ["login.dat", "copy.dat"].map(|name| folder.path().join(name));
    fs::write(&file, "login").unwrap();
    let mut options = fs::File::options();
    let locked = options.read(true).share_mode(0).open(&file).unwrap();
    let error = fsutil::copy_file(&file, &copy).unwrap_err();
    assert_eq!(error.cause(), Some(Cause::Locked));
    drop(locked);
    fsutil::copy_file(&file, &copy).unwrap();
}

#[test]
fn windows_names_the_folders_of_the_user() {
    for folder in [
        Folder::Home,
        Folder::Roaming,
        Folder::Local,
        Folder::ProgramData,
        Folder::ProgramFiles,
        Folder::ProgramFilesX86,
        Folder::Documents,
        Folder::Desktop,
        Folder::PublicDesktop,
        Folder::StartMenu,
        Folder::CommonStartMenu,
    ] {
        let path = Windows.folder(folder);
        assert!(path.as_ref().is_some_and(|p| p.is_dir()), "{folder:?}");
    }
    for (name, folder) in [
        ("USERPROFILE", Folder::Home),
        ("AppData", Folder::Roaming),
        ("LOCALAPPDATA", Folder::Local),
        ("ProgramFiles(x86)", Folder::ProgramFilesX86),
    ] {
        let variable = Windows.variable(name).map(PathBuf::from);
        assert_eq!(variable, Windows.folder(folder), "{name}");
    }
    assert_eq!(Windows.variable("RASwitcher-test"), None);
    assert_eq!(Windows.variable(""), None);
}

#[test]
fn the_free_space_counts_for_a_folder_that_is_still_missing() {
    let folder = tempfile::tempdir().unwrap();
    let below = folder.path().join("a").join("b");
    assert!(Windows.free_space(&below).unwrap() > 1_000_000);
}

#[test]
fn the_user_has_the_id_that_windows_shows() {
    let id = Windows.user_id().unwrap();
    assert!(id.starts_with("S-1-5-"));
    let shown = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output();
    let shown = String::from_utf8_lossy(&shown.unwrap().stdout).into_owned();
    assert!(shown.contains(&format!("\"{id}\"")));
    assert!(!Windows.is_elevated() || Windows.can_elevate());
}

#[test]
fn a_time_zone_changes_only_the_offset() {
    for local in [
        datetime!(2026-01-15 12:00:00.123456789),
        datetime!(2026-07-15 23:59:59.999999999),
    ] {
        let utc = Windows.local_to_utc(local);
        assert!(utc.offset().is_utc());
        assert_eq!(Windows.utc_to_local(utc), local);
        assert!((utc - local.assume_utc()).unsigned_abs() <= 14 * 3600 * SECOND);
    }
    let age = time::OffsetDateTime::now_utc() - Windows.now();
    assert!(age.unsigned_abs() < SECOND);
}
