//! The system layer on Windows, with a program and with registry keys that the tests make
//! themselves. Their names begin with `RASwitcher-test`, and they are gone afterwards.
#![cfg(windows)]

#[path = "windows_layer/real_files.rs"]
mod real_files;

use std::cell::RefCell;
use std::fs;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use raswitcher_core::error::{Cause, Error};
use raswitcher_core::fsutil;
use raswitcher_core::jobs::{Jobs, Request, Task};
use raswitcher_core::launcher::{Launcher, Step};
use raswitcher_core::os::windows::{Windows, wait_for_end};
use raswitcher_core::os::{
    Clock, Close, CloseMethod, Credential, Credentials, Folder, Folders, Hive, Key, Network, Owner,
    Packages, Programs, Protection, Registry, ServiceState, Services, Session, Start, Value,
    running,
};
use raswitcher_core::switch::Done;
use raswitcher_core::vault::Vault;
use real_files::{OnStep, RealFiles};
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
        let program = self.path(place);
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::copy(dummy_launcher(), &program).unwrap();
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

/// Cargo builds the examples together with the tests: into `examples` of the build folder, and into a
/// folder next to the one of this test. An old copy can be in the other place, so the newest counts.
fn dummy_launcher() -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let next_to_it = tests.ancestors().nth(3).and_then(|all| all.read_dir().ok());
    let next_to_it = next_to_it.into_iter().flatten().flatten();
    let next_to_it = next_to_it.map(|folder| folder.path().join("out"));
    // The measurement of the coverage has a build folder of its own inside the normal one, and does
    // not build the examples.
    let examples = tests.ancestors().flat_map(|folder| {
        [
            folder.join("examples"),
            folder.join("debug").join("examples"),
        ]
    });
    let copies = next_to_it
        .chain(examples)
        .map(|folder| folder.join("dummy_launcher.exe"));
    let newest = copies
        .filter_map(|file| Some((fs::metadata(&file).ok()?.modified().ok()?, file)))
        .max();
    let (_, file) = newest.expect("build it first: cargo build --example dummy_launcher");
    file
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

/// OBS Studio is such a program. Closing one of its hidden windows took it 5 seconds and force.
#[test]
fn hidden_windows_are_left_alone_while_a_visible_one_closes_the_program() {
    let mut stage = Stage::new();
    for more in ["--helper", "--dialog"] {
        let program = stage.program();
        let args = ["--window", "RASwitcher-test", "--close", "600", more];
        stage.run(&program, &args);
        let time = stage.close(&program, ASK);
        assert!(stage.closed_by_itself(&program), "{more}");
        assert!(time < 2 * SECOND, "{more}: {time:?}");
    }
}

#[test]
fn a_launcher_that_only_hides_its_window_closes_by_its_hidden_one() {
    let mut stage = Stage::new();
    let program = stage.program();
    stage.run(
        &program,
        &["--window", "RASwitcher-test", "--hides", "--tray"],
    );
    let time = stage.close(&program, ASK);
    assert!(stage.closed_by_itself(&program));
    assert!(time < 4 * SECOND, "{time:?}");
}

#[test]
fn a_launcher_that_does_not_close_is_ended() {
    let mut stage = Stage::new();
    let program = stage.program();
    stage.run(
        &program,
        &["--window", "RASwitcher-test", "--close", "never"],
    );
    let time = stage.close(&program, ASK);
    assert!(!runs(&program));
    assert!(!stage.closed_by_itself(&program));
    assert!((5 * SECOND..12 * SECOND).contains(&time), "{time:?}");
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

/// For the tests that need or end programs with the name of the test program.
static OWN_NAME: Mutex<()> = Mutex::new(());

#[test]
fn the_app_itself_is_never_ended() {
    let _guard = OWN_NAME.lock().unwrap_or_else(|e| e.into_inner());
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
    let _guard = OWN_NAME.lock().unwrap_or_else(|e| e.into_inner());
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

#[test]
fn a_program_that_is_closed_with_keys_closes_by_itself() {
    let mut stage = Stage::new();
    let program = stage.program();
    // The program brings its own window up, or it is not there any more.
    let front = start(&program, &["--front", "RASwitcher-test"]);
    let missing = start(&stage.path("no.exe"), &[]);
    for open in [front, missing] {
        stage.run(&program, &["--window", "RASwitcher-test"]);
        stage.close(&program, CloseMethod::AltF4 { open });
        assert!(stage.closed_by_itself(&program));
        assert!(!runs(&program));
        fs::remove_file(stage.report(&program).join("closed")).unwrap();
    }
    // It is not opened only to be closed.
    let open = start(
        &program,
        &["--make", stage.path("opened").to_str().unwrap()],
    );
    stage.close(&program, CloseMethod::AltF4 { open });
    assert!(!stage.path("opened").exists());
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
    let changed: Vec<_> = values
        .iter()
        .filter_map(|(name, value)| {
            Windows.set_value(&key.0, name, value).unwrap();
            let back = Windows.value(&key.0, name).unwrap();
            (back.as_ref() != Some(value)).then_some((name, back))
        })
        .collect();
    assert!(changed.is_empty(), "{changed:?}");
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

// Credentials and protected data

/// Deletes the credentials of this target at the end.
struct TestCredential(String);

impl TestCredential {
    fn new() -> Self {
        Self(new_name())
    }

    fn with(&self, target: &str, secret: &[u8]) -> Credential {
        Credential {
            target: target.into(),
            user: "coyote@example.com".into(),
            alias: String::new(),
            comment: "a test, ünï".into(),
            persist: 2,
            secret: secret.into(),
        }
    }

    fn all(&self) -> Vec<Credential> {
        Windows.credentials(&self.0).unwrap()
    }

    fn delete(&self) {
        for credential in self.all() {
            Windows.delete_credential(&credential.target).unwrap();
        }
    }
}

impl Drop for TestCredential {
    fn drop(&mut self) {
        for front in ["", "LegacyGeneric:target="] {
            let _ = Windows.delete_credential(&format!("{front}{}", self.0));
        }
    }
}

/// `assert_eq!` would only say that they are hidden.
fn assert_same(one: &[Credential], other: &[Credential]) {
    let parts = |all: &[Credential]| -> Vec<_> {
        let mut all: Vec<_> = all
            .iter()
            .cloned()
            .map(|c| (c.target, c.user, c.alias, c.comment, c.persist, c.secret))
            .collect();
        all.sort();
        all
    };
    assert_eq!(parts(one), parts(other));
}

#[test]
fn a_credential_comes_back_as_it_was() {
    let test = TestCredential::new();
    assert_same(&test.all(), &[]);
    for secret in [&b"\0\xff secret"[..], &[], &[7; 2560]] {
        let written = test.with(&test.0, secret);
        Windows.write_credential(&written).unwrap();
        let mut all = test.all();
        // Windows also finds it under the older form of its name, and Wine does not.
        if let Some(older) = all.get_mut(1) {
            assert_eq!(older.target, format!("LegacyGeneric:target={}", test.0));
            older.target.clone_from(&test.0);
            assert_same(&all, &[written.clone(), written]);
        } else {
            assert_same(&all, &[written]);
        }
    }
    test.delete();
    assert_same(&test.all(), &[]);
    Windows.delete_credential(&test.0).unwrap();
}

#[test]
fn both_forms_of_a_credential_can_be_put_back() {
    let test = TestCredential::new();
    let older = format!("LegacyGeneric:target={}", test.0);
    for forms in [vec![&older], vec![&test.0, &older]] {
        for target in forms {
            let secret = target.as_bytes();
            Windows
                .write_credential(&test.with(target, secret))
                .unwrap();
        }
        let saved = test.all();
        assert!(!saved.is_empty());
        test.delete();
        assert_same(&test.all(), &[]);
        for credential in &saved {
            Windows.write_credential(credential).unwrap();
        }
        assert_same(&test.all(), &saved);
        test.delete();
    }
}

#[test]
fn a_credential_that_windows_does_not_take_is_an_error() {
    let test = TestCredential::new();
    if !on_wine() {
        // Wine has no limit.
        let too_long = test.with(&test.0, &[0; 100_000]);
        assert!(Windows.write_credential(&too_long).is_err());
    }
    let with_zero = test.with(&format!("{}\0x", test.0), b"x");
    assert!(Windows.write_credential(&with_zero).is_err());
    assert_same(&test.all(), &[]);
}

#[test]
fn protected_data_can_be_opened_again_and_not_when_it_is_damaged() {
    for plain in [&b"a key"[..], &[], &[7; 100_000]] {
        let protected = Windows.protect(plain).unwrap();
        assert!(plain.is_empty() || !protected.windows(plain.len()).any(|part| part == plain));
        assert_eq!(Windows.unprotect(&protected).unwrap(), plain);
    }
    let mut damaged = Windows.protect(b"a key").unwrap();
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    assert!(Windows.unprotect(&damaged).is_err());
    assert!(Windows.unprotect(b"never protected").is_err());
    assert!(Windows.unprotect(&[]).is_err());
}

// Services and Store packages

#[test]
fn a_service_is_missing_or_has_a_state() {
    let missing = new_name();
    assert_eq!(Windows.service(&missing).unwrap(), ServiceState::Missing);
    for error in [
        Windows.stop_service(&missing),
        Windows.start_service(&missing),
    ] {
        assert_eq!(error.unwrap_err().cause(), Some(Cause::NotFound));
    }
    if !on_wine() {
        // Windows cannot run without it.
        assert_eq!(Windows.service("RpcSs").unwrap(), ServiceState::Running);
    }
}

#[test]
fn a_store_package_is_missing_or_has_a_folder() {
    let missing = "RASwitcher-test_8wekyb3d8bbwe";
    assert_eq!(Windows.package_folder(missing), None);
    let error = Windows.open_package(missing).unwrap_err();
    assert_eq!(error.cause(), Some(Cause::NotFound));
    assert_eq!(Windows.package_of(std::process::id()), None);
    if on_wine() {
        return; // It has no packages.
    }
    // The folders of Windows' own packages have the family as their name.
    let windows = PathBuf::from(Windows.variable("SystemRoot").unwrap());
    let families = fs::read_dir(windows.join("SystemApps")).unwrap();
    let mut families = families.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let found = families.find_map(|family| Windows.package_folder(&family));
    assert!(found.is_some_and(|folder| folder.is_dir()));
}

// Network

/// Answers requests from this PC until the test ends. Returns its port.
#[cfg(feature = "demo")]
fn server() -> u16 {
    use std::io::Write;
    use std::net::TcpStream;

    fn answer(mut client: TcpStream) -> std::io::Result<()> {
        let mut request = String::new();
        BufReader::new(&client).read_line(&mut request)?;
        let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
        let status = |status: &str, more: &str, body: &str| {
            let length = body.len();
            format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\n{more}Content-Length: {length}\r\n\r\n{body}"
            )
        };
        let moved = |to: &str| status("302 Found", &format!("Location: {to}\r\n"), "moved");
        match path.as_str() {
            "/slow" => std::thread::sleep(5 * SECOND),
            "/drops" => {
                client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n")?;
                for _ in 0..50 {
                    client.write_all(b".")?;
                    std::thread::sleep(SECOND / 10);
                }
            }
            _ => {}
        }
        let answer = match path.as_str() {
            "/file" | "/slow" => status("200 OK", "", "hello"),
            "/large" => status("200 OK", "", &"x".repeat(100_000)),
            "/moved" => moved("/file"),
            "/circle" => moved("/circle"),
            "/away" => moved("https://evil.example/file"),
            _ => status("404 Not Found", "", "nothing here"),
        };
        client.write_all(answer.as_bytes())
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            std::thread::spawn(|| answer(client));
        }
    });
    port
}

#[cfg(feature = "demo")]
#[test]
fn a_file_is_loaded_within_its_limits() {
    let port = server();
    let get = |path: &str, max_bytes, max_time| {
        Windows.get(&raswitcher_core::os::Request {
            url: &format!("http://127.0.0.1:{port}{path}"),
            hosts: &["127.0.0.1"],
            max_bytes,
            max_time,
        })
    };
    let limit = 20 * SECOND;
    assert_eq!(get("/file", 5, limit).unwrap(), b"hello");
    assert_eq!(get("/moved", 5, limit).unwrap(), b"hello");
    assert_eq!(get("/large", 100_000, limit).unwrap().len(), 100_000);
    for (path, max_bytes, reason) in [
        ("/file", 4, "the answer is too long"),
        ("/large", 99_999, "the answer is too long"),
        ("/missing", 1000, "the server answered with 404"),
        ("/circle", 1000, "too many redirects"),
        ("/away", 1000, "this server is not allowed"),
    ] {
        let error = get(path, max_bytes, limit).unwrap_err();
        assert_eq!(error.to_string(), reason, "{path}");
    }
    for path in ["/slow", "/drops"] {
        let begin = Instant::now();
        assert!(get(path, 1000, SECOND).is_err(), "{path}");
        assert!(begin.elapsed() < 3 * SECOND, "{path}");
    }
}

/// A server for https with a certificate that nobody trusts, as the Riot Client has one. It answers
/// with the login that it was asked with.
struct Untrusted {
    server: Child,
    port: u16,
}

impl Untrusted {
    fn new() -> Self {
        const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$crypto = 'System.Security.Cryptography'
$key = [Security.Cryptography.RSA]::Create(2048)
$request = New-Object "$crypto.X509Certificates.CertificateRequest" 'CN=RASwitcher-test', $key,
    ([Security.Cryptography.HashAlgorithmName]::SHA256),
    ([Security.Cryptography.RSASignaturePadding]::Pkcs1)
$now = [DateTimeOffset]::UtcNow
$made = $request.CreateSelfSigned($now.AddDays(-3), $now.AddDays(-1))
$file = $made.Export('Pfx', 'test')
$certificate = New-Object "$crypto.X509Certificates.X509Certificate2" $file, 'test'
$listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
$listener.Start()
[Console]::Out.WriteLine($listener.LocalEndpoint.Port)
while ($true) {
    $client = $listener.AcceptTcpClient()
    try {
        $stream = New-Object Net.Security.SslStream $client.GetStream()
        $stream.AuthenticateAsServer($certificate)
        $reader = New-Object IO.StreamReader $stream
        $body = $reader.ReadLine()
        while ($line = $reader.ReadLine()) {
            if ($line -like 'Authorization:*') { $body += '|' + $line }
        }
        $answer = "HTTP/1.1 200 OK`r`nConnection: close`r`nContent-Length: $($body.Length)`r`n`r`n$body"
        $bytes = [Text.Encoding]::ASCII.GetBytes($answer)
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
    } catch {} finally { $client.Close() }
}"#;
        let mut server = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        let mut output = BufReader::new(server.stdout.take().unwrap());
        output.read_line(&mut port).unwrap();
        let port = port.trim().parse();
        let mut server = Self { server, port: 0 };
        server.port = port.expect("the server did not start");
        server
    }
}

impl Drop for Untrusted {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[test]
fn a_certificate_that_nobody_trusts_is_good_only_for_a_program_on_this_pc() {
    if on_wine() {
        return; // It has no PowerShell.
    }
    let server = Untrusted::new();
    let local = |port, path| Windows.get_local(port, path, "riot", "secret", 20 * SECOND);
    assert_eq!(
        String::from_utf8(local(server.port, "/a/b?c").unwrap()).unwrap(),
        "GET /a/b?c HTTP/1.1|Authorization: Basic cmlvdDpzZWNyZXQ="
    );
    let error = Windows.get(&raswitcher_core::os::Request {
        url: &format!("https://127.0.0.1:{}/", server.port),
        hosts: &["127.0.0.1"],
        max_bytes: 1000,
        max_time: 20 * SECOND,
    });
    // ERROR_WINHTTP_SECURE_FAILURE and ERROR_WINHTTP_SECURE_CHANNEL_ERROR
    let code = error.unwrap_err().os_code();
    assert!(matches!(code, Some(12175 | 12157)), "{code:?}");
}

#[test]
fn a_program_that_does_not_listen_is_an_error() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let begin = Instant::now();
    assert!(Windows.get_local(port, "/", "a", "b", 10 * SECOND).is_err());
    assert!(begin.elapsed() < 11 * SECOND);
}

// A whole switch

/// The launcher, its login, its registry key, the app's folder and the encryption are all real.
#[test]
fn a_whole_switch_keeps_every_login() {
    let mut stage = Stage::new();
    let program = stage.program();
    let key = TestKey::new();
    let data = stage.path("data");
    fs::create_dir_all(&data).unwrap();
    let app = stage.path("app");
    let system = Arc::new(Windows);
    let jobs = Jobs::new(&app, system.clone());
    let mut launchers: Vec<Box<dyn Launcher>> = vec![Box::new(RealFiles {
        program: program.clone(),
        data: data.clone(),
        key: key.0.clone(),
        vault: Vault::new(app.join("Vault"), system),
    })];
    let types = |user: &str| fs::write(data.join("password"), user).unwrap();
    let launcher = real_files::KEY.to_owned();
    let mut run = |task, on_step: &dyn Fn(Step)| {
        jobs.run(&mut launchers, &Request::new(task), &OnStep(on_step))
    };

    // Coyote is signed in and the launcher is open. Then the user adds Grizzly.
    let args = ["--login", data.to_str().unwrap(), "--key", &key.0.path];
    stage.run(&program, &args);
    types("coyote");
    assert!(within(10 * SECOND, || data.join("login.dat").exists()));
    let added = run(
        Task::Add {
            launcher: launcher.clone(),
        },
        &|step| {
            if step == Step::WaitingForSignIn {
                types("grizzly");
            }
        },
    );
    assert!(matches!(added, Ok(Done::SignedIn { account, .. }) if account.id == "grizzly"));

    let switch = |account: &str| Task::Switch {
        launcher: launcher.clone(),
        account: account.into(),
        wish: None,
    };
    // Each start uses the login up, so the second round needs what the first one has saved.
    for user in ["coyote", "grizzly", "coyote", "grizzly"] {
        let done = run(switch(user), &|_| {}).unwrap();
        assert!(
            matches!(&done, Done::Switched { account, confirmed: true, .. } if account.id == user),
            "{done:?}"
        );
    }

    // Another program has a file of the login open, so the switch fails and Grizzly comes back.
    let locked = RefCell::new(None);
    let stopped = run(switch("coyote"), &|step| match step {
        Step::Writing => {
            let mut options = fs::File::options();
            let file = options.read(true).share_mode(0);
            *locked.borrow_mut() = Some(file.open(data.join("settings.ini")).unwrap());
        }
        Step::GoingBack => *locked.borrow_mut() = None,
        _ => {}
    });
    let stopped = stopped.unwrap_err();
    assert_eq!(stopped.previous.unwrap().id, "grizzly");
    assert_eq!(jobs.interrupted().unwrap(), None);
    let id = |title: &str| {
        let all = Windows.programs().unwrap();
        let mut ours = all.iter().filter(|p| p.name == name_of(&program));
        ours.any(|p| Windows.window_title(p.id).as_deref() == Some(title))
    };
    assert!(within(10 * SECOND, || id("grizzly")));
    let done = run(switch("coyote"), &|_| {});
    assert!(
        matches!(
            done,
            Ok(Done::Switched {
                confirmed: true,
                ..
            })
        ),
        "{done:?}"
    );
}
