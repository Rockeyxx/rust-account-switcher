//! The six steps, adding an account, the way back and the note of the job, with a made-up launcher.
//! No mistake here may cost the user a login, so every step fails, crashes and is cut off once.
//!
//! Each line of a table is one case. After it the test signs in with every saved account and looks
//! whether its login still works.

#[path = "switch/made_up.rs"]
mod made_up;

use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use made_up::{
    KEY, MadeUp, PROGRAM, Scene, Style, World, crash, end_app, fail, launcher_starts, lock,
    open_for_other_user, stop_with,
};
use raswitcher_core::error::{Error, Problem, Result};
use raswitcher_core::jobs::{Jobs, Request, Task};
use raswitcher_core::launcher::{Launcher, SignedIn, Step};
use raswitcher_core::os::Clock;
use raswitcher_core::os::fake::Call;
use raswitcher_core::settings::Settings;
use raswitcher_core::switch::{Again, Done, Stopped};

/// Another program has the file open.
const LOCKED: i32 = if cfg!(windows) { 32 } else { 16 };
const ACCESS_DENIED: i32 = if cfg!(windows) { 5 } else { 13 };
const DISK_FULL: i32 = if cfg!(windows) { 112 } else { 28 };

const PLAIN: Style = Style {
    own_ids: false,
    like_steam: false,
    like_xbox: false,
    closes_before_save: false,
    not_remembered: false,
    names_halves: false,
};
const OWN_IDS: Style = Style {
    own_ids: true,
    ..PLAIN
};
const STEAM: Style = Style {
    like_steam: true,
    ..PLAIN
};
const XBOX: Style = Style {
    like_xbox: true,
    ..PLAIN
};

/// The app after a start, on a made-up PC.
struct App {
    world: World,
    jobs: Jobs,
    launchers: Vec<Box<dyn Launcher>>,
    /// Counts the jobs, so that what a test plans for one job does not happen in the next one.
    job: Arc<AtomicU32>,
}

impl App {
    fn start(world: World) -> Self {
        let scene = world.scene.clone();
        let jobs = Jobs::new(scene.app(), scene.pc.clone());
        let vault = raswitcher_core::vault::Vault::new(scene.app().join("Vault"), scene.pc.clone());
        Self {
            world,
            jobs,
            launchers: vec![Box::new(MadeUp { scene, vault })],
            job: Arc::default(),
        }
    }

    /// Grizzly is signed in, Coyote is saved, and the launcher is open. Every test gets a copy,
    /// because copying is much faster than doing the jobs again.
    fn with_two_accounts(style: Style) -> Self {
        static READY: Mutex<Vec<World>> = Mutex::new(Vec::new());
        let mut ready = lock(&READY);
        if !ready.iter().any(|world| world.scene.style == style) {
            ready.push(Self::make_two_accounts(style));
        }
        let world = ready.iter().find(|world| world.scene.style == style);
        Self::start(world.expect("just made").scene.copied())
    }

    /// Both logins come from real jobs, and the labels tell the accounts apart when the app makes the
    /// IDs.
    fn make_two_accounts(style: Style) -> World {
        let mut app = Self::start(World::new(style));
        let scene = app.scene();
        scene.open_launcher();
        scene.sign_in("coyote");
        app.sign_in_after(3, "grizzly");
        app.say_signed_in_after(5);
        let done = app.run(add());
        assert!(done.starts_with("signed in"), "{done}");
        for user in ["coyote", "grizzly"] {
            let accounts = app.jobs.accounts.read().unwrap();
            let id = match accounts.of(KEY) {
                [first, _] if user == "coyote" => first.id.clone(),
                [_, second] => second.id.clone(),
                other => panic!("{other:?}"),
            };
            let label = |a: &mut raswitcher_core::accounts::Accounts| a.set_label(KEY, &id, user);
            app.jobs.accounts.change(label).unwrap();
        }
        assert_eq!(scene.state(), "grizzly");
        app.world
    }

    fn scene(&self) -> Arc<Scene> {
        self.world.scene.clone()
    }

    fn id(&self, user: &str) -> String {
        let accounts = self.jobs.accounts.read().unwrap();
        let account = accounts.of(KEY).iter().find(|a| shown(a) == user);
        account.map_or(user.into(), |a| a.id.clone())
    }

    fn switch_to(&self, user: &str) -> Request {
        Request::new(Task::Switch {
            launcher: KEY.into(),
            account: self.id(user),
            wish: None,
        })
    }

    fn sign_in_to(&self, user: &str) -> Request {
        Request::new(Task::SignIn {
            launcher: KEY.into(),
            account: self.id(user),
        })
    }

    fn sign_in_after(&self, seconds: u64, user: &'static str) {
        self.later(seconds, move |scene| scene.sign_in(user));
    }

    fn say_signed_in_after(&self, seconds: u64) {
        self.later(seconds, |s| s.says_signed_in.store(true, Ordering::SeqCst));
    }

    fn cancel_after(&self, seconds: u64) {
        self.later(seconds, |s| s.cancel.store(true, Ordering::SeqCst));
    }

    /// What the user does while the next job runs.
    fn later(&self, seconds: u64, event: impl FnOnce(&Scene) + Send + 'static) {
        let scene = Arc::downgrade(&self.world.scene);
        let (job, now) = (self.job.load(Ordering::SeqCst), self.job.clone());
        let event = move |_: &_| match scene.upgrade() {
            Some(scene) if now.load(Ordering::SeqCst) == job => event(&scene),
            _ => {}
        };
        let pc = &self.world.scene.pc;
        pc.after(Duration::from_secs(seconds), event);
    }

    /// Does a job, and says in a few words how it has ended.
    fn run(&mut self, request: Request) -> String {
        let scene = self.scene();
        lock(&scene.steps).clear();
        lock(&scene.moments).clear();
        scene.cancel.store(false, Ordering::SeqCst);
        scene.says_signed_in.store(false, Ordering::SeqCst);
        // Without this a mistake in the waiting would let the test run forever.
        self.cancel_after(3600);
        let begin = scene.pc.now();
        let result = self.jobs.run(&mut self.launchers, &request, &*scene);
        self.job.fetch_add(1, Ordering::SeqCst);
        let took = scene.pc.now() - begin;
        assert!(took.whole_seconds() < 3600, "waits without an end");
        in_words(&result)
    }

    fn put_back(&mut self, agreed: bool) -> String {
        let mut request = Request::new(Task::PutBack);
        if agreed {
            request.answers.agree(Problem::Interrupted);
        }
        self.run(request)
    }

    /// Signs in with every saved account, and returns those whose login does not work any more.
    fn lost_logins(&mut self) -> Vec<String> {
        let accounts = self.jobs.accounts.read().unwrap();
        let users: Vec<String> = accounts.of(KEY).iter().map(shown).collect();
        let mut lost = Vec::new();
        for user in users {
            self.run(self.switch_to(&user));
            if self.scene().state() != user {
                lost.push(user);
            }
        }
        lost
    }

    /// What has to be true after every job that has come to an end.
    #[track_caller]
    fn is_settled(&self, case: &str) {
        let scene = self.scene();
        assert!(
            scene.everything_happened(),
            "{case}: a planned moment never came, only {:?}",
            lock(&scene.moments)
        );
        assert!(!scene.app().join("switch.json").exists(), "{case}: a note");
        let work = scene.app().join("Vault/work");
        let left = fs::read_dir(work).map_or(0, Iterator::count);
        assert_eq!(left, 0, "{case}: unencrypted files stay behind");
    }

    fn note(&self) -> bool {
        self.scene().app().join("switch.json").exists()
    }
}

fn add() -> Request {
    Request::new(Task::Add {
        launcher: KEY.into(),
    })
}

fn shown(account: &raswitcher_core::accounts::Account) -> String {
    let label = Some(&account.label).filter(|label| !label.is_empty());
    label.unwrap_or(&account.id).clone()
}

fn in_words(result: &Result<Done, Stopped>) -> String {
    match result {
        Ok(Done::Switched {
            account, confirmed, ..
        }) => {
            let sure = if *confirmed { "" } else { ", not confirmed" };
            format!("switched to {}{sure}", shown(account))
        }
        Ok(Done::SignedIn {
            account,
            was_saved,
            instead_of,
            not_remembered,
        }) => {
            let mut words = format!("signed in {}", shown(account));
            if *was_saved {
                words += ", was saved";
            }
            if let Some(asked) = instead_of {
                words += &format!(", instead of {}", shown(asked));
            }
            if *not_remembered {
                words += ", for 30 days";
            }
            words
        }
        Ok(Done::PutBack(account)) => {
            format!(
                "put back {}",
                account.as_ref().map_or("nobody".into(), shown)
            )
        }
        Ok(Done::Renewed { .. }) => unreachable!("only Steam renews logins"),
        Ok(Done::Nothing) => "nothing".into(),
        Err(stopped) => {
            let why = match &stopped.error {
                Error::Problem(problem) => problem.code().to_owned(),
                other => format!("{other:?}"),
            };
            match stopped.again {
                Again::Same => why,
                again => format!("{why}, then {again:?}"),
            }
        }
    }
}

// Each step fails once, and the job crashes once in each

/// The moment, how the job ends, and who is signed in then.
type Failure = (&'static str, &'static str, &'static str);

const FAILURES_OF_A_SWITCH: [Failure; 14] = [
    ("check", "SwitchFailed", "grizzly"),
    ("close", "SwitchFailed", "grizzly"),
    ("closed", "SwitchFailed", "grizzly"),
    ("save", "SwitchFailed", "grizzly"),
    ("saved", "SwitchFailed", "grizzly"),
    ("write", "SwitchFailed", "grizzly"),
    ("write after settings.ini", "SwitchFailed", "grizzly"),
    ("write after registry", "SwitchFailed", "grizzly"),
    ("write after login.dat", "SwitchFailed", "grizzly"),
    ("written", "SwitchFailed", "grizzly"),
    ("start", "DidNotStart, then Open", "coyote"),
    ("started", "DidNotStart, then Open", "coyote"),
    ("confirm", "switched to coyote, not confirmed", "coyote"),
    ("finish", "switched to coyote", "coyote"),
];

const FAILURES_OF_A_SIGN_IN: [Failure; 18] = [
    ("check", "SwitchFailed", "grizzly"),
    ("close", "SwitchFailed", "grizzly"),
    ("save", "SwitchFailed", "grizzly"),
    ("saved", "SwitchFailed", "grizzly"),
    ("write", "SwitchFailed", "grizzly"),
    ("write after settings.ini", "SwitchFailed", "grizzly"),
    ("write after login.dat", "SwitchFailed", "grizzly"),
    ("written", "SwitchFailed", "grizzly"),
    ("start", "SwitchFailed", "grizzly"),
    ("started", "SwitchFailed", "grizzly"),
    ("wait", "signed in jellyfish", "jellyfish"),
    ("wait 5", "signed in jellyfish", "jellyfish"),
    ("close 2", "SwitchFailed", "grizzly"),
    ("save 2", "SwitchFailed", "grizzly"),
    ("saved 2", "SwitchFailed", "grizzly"),
    ("start 2", "DidNotStart, then Open", "jellyfish"),
    ("started 2", "DidNotStart, then Open", "jellyfish"),
    ("finish", "signed in jellyfish", "jellyfish"),
];

/// In the Xbox app the user signs out by hand, so nothing is written on the way forward.
const FAILURES_OF_A_SIGN_IN_BY_HAND: [Failure; 7] = [
    ("check", "SwitchFailed", "grizzly"),
    ("save", "SwitchFailed", "grizzly"),
    ("start", "SwitchFailed", "grizzly"),
    ("started", "SwitchFailed", "grizzly"),
    ("wait 2", "signed in jellyfish", "jellyfish"),
    ("save 2", "SwitchFailed", "grizzly"),
    ("finish", "signed in jellyfish", "jellyfish"),
];

#[test]
fn a_failed_switch_leaves_one_of_the_two_accounts_signed_in() {
    for style in [PLAIN, OWN_IDS, STEAM] {
        for (moment, ends, signed_in) in FAILURES_OF_A_SWITCH {
            each_way_to_fail(style, moment, ends, signed_in, |app| {
                app.switch_to("coyote")
            });
        }
    }
    each_way_to_fail(
        OWN_IDS,
        "write after id.txt",
        "SwitchFailed",
        "grizzly",
        |app| app.switch_to("coyote"),
    );
}

#[test]
fn a_failed_sign_in_puts_the_earlier_account_back() {
    for (moment, ends, signed_in) in FAILURES_OF_A_SIGN_IN {
        each_way_to_fail(CLOSES, moment, ends, signed_in, |app| {
            app.sign_in_after(3, "jellyfish");
            app.say_signed_in_after(5);
            add()
        });
    }
    for (moment, ends, signed_in) in FAILURES_OF_A_SIGN_IN_BY_HAND {
        each_way_to_fail(XBOX, moment, ends, signed_in, |app| {
            app.sign_in_after(3, "jellyfish");
            add()
        });
    }
}

fn each_way_to_fail(
    style: Style,
    moment: &str,
    ends: &str,
    signed_in: &str,
    job: impl Fn(&App) -> Request,
) {
    for crashes in [false, true] {
        for open in [false, true] {
            let case = format!("{style:?}, {moment}, crashes: {crashes}, open: {open}");
            let mut app = App::with_two_accounts(style);
            let scene = app.scene();
            if !open {
                scene.close_launcher();
            }
            let request = job(&app);
            if crashes {
                scene.plan(moment, crash);
            } else {
                scene.plan(moment, fail(LOCKED));
            }
            assert_eq!(app.run(request), ends, "{case}");
            assert_eq!(scene.state(), signed_in, "{case}");
            app.is_settled(&case);
            if signed_in == "grizzly" && !style.like_xbox {
                assert_eq!(scene.is_open(), open, "{case}: open as before");
            }
            assert_eq!(app.lost_logins(), [""; 0], "{case}");
        }
    }
}

#[test]
fn after_a_failed_start_the_launcher_can_be_started_alone() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("start", fail(LOCKED));
    let request = app.switch_to("coyote");
    assert_eq!(app.run(request), "DidNotStart, then Open");
    assert!(!scene.is_open());
    let open = Task::Open {
        launcher: KEY.into(),
    };
    assert_eq!(app.run(Request::new(open)), "nothing");
    assert!(scene.is_open());
    assert_eq!(scene.state(), "coyote");
}

#[test]
fn a_note_that_cannot_be_written_stops_the_job_before_the_first_change() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("saved", |scene| {
        fs::create_dir(scene.app().join("switch.json")).unwrap();
        Ok(())
    });
    let request = app.switch_to("coyote");
    assert_eq!(app.run(request), "SwitchFailed");
    assert!(!lock(&scene.moments).contains(&"write".into()));
    assert_eq!(scene.state(), "grizzly");
    app.is_settled("no note");
    assert_eq!(app.lost_logins(), [""; 0]);

    let mut app = App::with_two_accounts(XBOX);
    let scene = app.scene();
    scene.plan("save", |scene| {
        fs::create_dir(scene.app().join("switch.json")).unwrap();
        Ok(())
    });
    assert_eq!(app.run(add()), "SwitchFailed");
    assert!(!lock(&scene.steps).contains(&Step::GoingBack));
    fs::remove_dir(scene.app().join("switch.json")).unwrap();
}

#[test]
fn a_note_that_cannot_be_marked_goes_before_the_launcher_starts() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("written", |scene| {
        let note = scene.app().join("switch.json");
        fs::remove_file(&note).unwrap();
        fs::create_dir(note).unwrap();
        Ok(())
    });
    scene.plan("start", end_app);
    assert_eq!(app.run(app.switch_to("coyote")), "switched to coyote");
    let mut app = App::start(scene.take_copy());
    assert_eq!(app.put_back(false), "nothing");
    assert_eq!(app.scene().state(), "coyote");
    assert_eq!(app.lost_logins(), [""; 0]);
}

// The way back

#[test]
fn the_way_back_is_tried_again() {
    let on_the_way = [
        "close",
        "closed",
        "write",
        "write after settings.ini",
        "write after login.dat",
        "written",
    ];
    for first in ["write after settings.ini", "written"] {
        for second in on_the_way {
            for times in [1, 2] {
                let case = format!("{first}, back: {second}, {times} times");
                let mut app = App::with_two_accounts(PLAIN);
                let scene = app.scene();
                scene.plan(first, fail(LOCKED));
                scene.plan(&format!("back: {second}"), fail(LOCKED));
                if times == 2 {
                    scene.plan(&format!("back: {second} 2"), crash);
                }
                let request = app.switch_to("coyote");
                assert_eq!(app.run(request), "SwitchFailed", "{case}");
                assert_eq!(scene.state(), "grizzly", "{case}");
                app.is_settled(&case);
                assert_eq!(app.lost_logins(), [""; 0], "{case}");
            }
        }
    }
}

/// The note stays then, and no job may save the half login over a good copy.
#[test]
fn a_way_back_that_fails_can_be_done_later() {
    // The launcher starts at the end, so that the user can sign in by hand. It uses the login that it
    // finds, and this one needs a new sign-in afterwards. Half a login has no effect.
    let moments = [
        ("write after settings.ini", "close", None),
        ("written", "close", Some("coyote")),
        ("written", "write", Some("coyote")),
        ("written", "write after settings.ini", None),
        ("written", "write after registry", None),
    ];
    for (first, moment, used) in moments {
        for leave_it in [false, true] {
            let case = format!("{first}, back: {moment}, leave it: {leave_it}");
            let mut app = App::with_two_accounts(PLAIN);
            let scene = app.scene();
            scene.plan(first, fail(LOCKED));
            for time in ["", " 2", " 3"] {
                scene.plan(&format!("back: {moment}{time}"), fail(LOCKED));
            }
            let request = app.switch_to("coyote");
            let ends = "PreviousNotPutBack, then PutBack";
            assert_eq!(app.run(request.clone()), ends, "{case}");
            assert!(app.note(), "{case}");

            // Every other job stops with the question first.
            let question = "Interrupted, then PutBack";
            assert_eq!(app.run(request.clone()), question, "{case}");
            assert_eq!(app.run(add()), question, "{case}");
            assert!(lock(&scene.moments).is_empty(), "{case}");

            if leave_it {
                assert_eq!(app.run(Request::new(Task::LeaveIt)), "nothing", "{case}");
            } else {
                assert_eq!(app.put_back(true), "put back grizzly", "{case}");
                assert_eq!(scene.state(), "grizzly", "{case}");
            }
            app.is_settled(&case);
            let lost = used.filter(|_| !leave_it).map_or(vec![], |used| vec![used]);
            assert_eq!(app.lost_logins(), lost, "{case}");
        }
    }
}

/// The way back has written everything, but the app does not know that.
#[test]
fn a_way_back_that_fails_at_its_end_needs_no_question() {
    for (style, moment) in [
        (PLAIN, "write after login.dat"),
        (PLAIN, "written"),
        (OWN_IDS, "write after id.txt"),
        (OWN_IDS, "written"),
    ] {
        for alone in [false, true] {
            let case = format!("{style:?}, {moment}, alone: {alone}");
            let mut app = App::with_two_accounts(style);
            let scene = app.scene();
            scene.plan("written", fail(LOCKED));
            for time in ["", " 2", " 3"] {
                scene.plan(&format!("back: {moment}{time}"), fail(LOCKED));
            }
            let request = app.switch_to("coyote");
            let ends = "PreviousNotPutBack, then PutBack";
            assert_eq!(app.run(request.clone()), ends, "{case}");
            if alone {
                assert_eq!(app.put_back(false), "AlreadySignedIn", "{case}");
                assert_eq!(*lock(&scene.moments), ["finish"], "{case}");
                assert_eq!(scene.state(), "grizzly", "{case}");
            } else {
                // Another job goes on right away, and saves this login first.
                assert_eq!(app.run(request), "switched to coyote", "{case}");
            }
            app.is_settled(&case);
            assert_eq!(app.lost_logins(), [""; 0], "{case}");
        }
    }
}

/// Grizzly has signed in without the app after a crash. That is no failure, but a service that is
/// still stopped is one.
#[test]
fn an_account_that_is_signed_in_already_is_only_named() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("written", end_app);
    app.run(app.switch_to("coyote"));
    let mut app = App::start(scene.take_copy());
    let scene = app.scene();
    let logs = scene.app().join("Logs");
    fs::remove_dir_all(&logs).unwrap();
    scene.pc.pass(Duration::from_secs(60));
    scene.sign_in("grizzly");

    scene.plan("finish", stop_with(Problem::ServiceDidNotStart));
    assert_eq!(app.put_back(false), "ServiceDidNotStart, then PutBack");
    // From now on the older login may only come back after a question.
    assert!(app.jobs.interrupted().unwrap().unwrap().opened);
    fs::remove_dir_all(&logs).unwrap();
    assert_eq!(app.put_back(false), "AlreadySignedIn");
    let log = fs::read_to_string(logs.join("raswitcher.log")).unwrap();
    assert!(log.contains("AlreadySignedIn"), "{log}");
    assert!(!log.contains("failed"), "{log}");
    assert_eq!(app.put_back(false), "nothing");
    app.is_settled("signed in already");
    assert_eq!(app.lost_logins(), [""; 0]);
}

/// Such a launcher could name an account whose login is only half there.
#[test]
fn a_launcher_that_can_name_half_a_login_is_not_believed() {
    let style = Style {
        names_halves: true,
        ..PLAIN
    };
    the_app_is_ended(
        style,
        None,
        (
            "write",
            Back,
            AsksAndMayLose("grizzly"),
            AsksAndMayLose("grizzly"),
        ),
        |app| app.switch_to("coyote"),
    );
}

/// The files of a launcher can stay behind when it is uninstalled.
#[test]
fn a_launcher_that_is_gone_shows_no_account() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("write", end_app);
    app.run(app.switch_to("coyote"));
    let mut app = App::start(scene.take_copy());
    let scene = app.scene();
    fs::remove_file(scene.launcher().join(PROGRAM)).unwrap();
    assert_eq!(app.put_back(false), "Interrupted, then PutBack");
    assert_eq!(app.put_back(true), "LauncherNotFound, then PutBack");
    assert!(app.note());
    assert_eq!(scene.state(), "grizzly");
    assert_eq!(app.run(Request::new(Task::LeaveIt)), "nothing");
    app.is_settled("gone");
}

#[test]
fn a_service_that_stays_stopped_is_named_and_the_note_stays() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("written", fail(LOCKED));
    for time in ["", " 2", " 3"] {
        scene.plan(&format!("back: write{time}"), fail(LOCKED));
    }
    scene.plan("back: finish later", stop_with(Problem::ServiceDidNotStart));
    let ends = app.run(app.switch_to("coyote"));
    assert_eq!(ends, "ServiceDidNotStart, then PutBack");
    assert!(app.note());
    assert_eq!(app.put_back(true), "put back grizzly");
    assert_eq!(scene.state(), "grizzly");
    app.is_settled("service");
}

#[test]
fn a_job_with_the_answer_puts_the_account_back_and_then_goes_on() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("start", end_app);
    let request = app.switch_to("coyote");
    app.run(request.clone());
    let mut app = App::start(scene.take_copy());
    let mut agreed = request;
    agreed.answers.agree(Problem::Interrupted);
    assert_eq!(app.run(agreed), "switched to coyote");
    assert_eq!(app.scene().state(), "coyote");
    app.is_settled("switch with the answer");
    assert_eq!(app.lost_logins(), [""; 0]);
}

// The app is ended, and nothing of the job runs any more

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// There is no note, so there is nothing to do.
    Nothing,
    /// The next start of the app puts Grizzly back without a question.
    Back,
    Asks,
    /// The same, but the launcher has used the login of this account since then. "Leave it" keeps the
    /// new login. "Sign Grizzly in" does not, because the repair never saves what it finds, and then
    /// this account needs a new sign-in.
    AsksAndMayLose(&'static str),
    /// Grizzly is signed in already, so the app says that and changes nothing.
    Stays,
}
use Next::{Asks, AsksAndMayLose, Back, Nothing, Stays};

/// The moment, and what the next start does if the launcher is closed, if it is open, and if it was
/// used and closed again.
type Ended = (&'static str, Next, Next, Next);

const ENDED_IN_A_SWITCH: [Ended; 13] = [
    ("check", Nothing, Nothing, Nothing),
    ("close", Nothing, Nothing, Nothing),
    ("save", Nothing, Nothing, Nothing),
    ("saved", Nothing, Nothing, Nothing),
    ("write", Back, Stays, Stays),
    ("write after settings.ini", Back, Asks, Asks),
    ("write after registry", Back, Asks, Asks),
    (
        "write after login.dat",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "written",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "start",
        Asks,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "started",
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    ("confirm", Nothing, Nothing, Nothing),
    ("finish", Nothing, Nothing, Nothing),
];

/// The app's own file with the ID comes last here, and the launcher does not need it. So it can use
/// a login that has no name yet.
const ENDED_IN_A_SWITCH_WITH_OWN_IDS: [Ended; 14] = [
    ("check", Nothing, Nothing, Nothing),
    ("close", Nothing, Nothing, Nothing),
    ("save", Nothing, Nothing, Nothing),
    ("saved", Nothing, Nothing, Nothing),
    ("write", Back, Stays, Stays),
    (
        "write after settings.ini",
        Back,
        AsksAndMayLose("grizzly"),
        AsksAndMayLose("grizzly"),
    ),
    (
        "write after login.dat",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "write after registry",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "write after id.txt",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "written",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "start",
        Asks,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "started",
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    ("confirm", Nothing, Nothing, Nothing),
    ("finish", Nothing, Nothing, Nothing),
];

const ENDED_IN_A_SIGN_IN: [Ended; 13] = [
    ("saved", Nothing, Nothing, Nothing),
    ("write", Back, Stays, Stays),
    ("write after settings.ini", Back, Asks, Asks),
    ("write after login.dat", Back, Asks, Asks),
    ("written", Back, Asks, Asks),
    ("start", Asks, Asks, Asks),
    ("started", Asks, Asks, Asks),
    ("wait", Asks, Asks, Asks),
    ("wait 5", Asks, Asks, Asks),
    ("save 2", Asks, Asks, Asks),
    ("saved 2", Asks, Asks, Asks),
    ("finish", Nothing, Nothing, Nothing),
    // The app is ended and the user had not signed in yet.
    ("wait 2", Asks, Asks, Asks),
];

/// Step 4 fails, and the app is ended on the way back.
const ENDED_ON_THE_WAY_BACK: [Ended; 7] = [
    (
        "back: close",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "back: write",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    ("back: write after settings.ini", Back, Asks, Asks),
    ("back: write after registry", Back, Asks, Asks),
    ("back: write after login.dat", Back, Stays, Stays),
    ("back: written", Back, Stays, Stays),
    ("back: start", Nothing, Nothing, Nothing),
];

const ENDED_ON_THE_WAY_BACK_WITH_OWN_IDS: [Ended; 8] = [
    (
        "back: close",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "back: write",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "back: write after settings.ini",
        Back,
        AsksAndMayLose("coyote"),
        AsksAndMayLose("coyote"),
    ),
    (
        "back: write after login.dat",
        Back,
        AsksAndMayLose("grizzly"),
        AsksAndMayLose("grizzly"),
    ),
    (
        "back: write after registry",
        Back,
        AsksAndMayLose("grizzly"),
        AsksAndMayLose("grizzly"),
    ),
    ("back: write after id.txt", Back, Stays, Stays),
    ("back: written", Back, Stays, Stays),
    ("back: start", Nothing, Nothing, Nothing),
];

/// The launcher closes before the login is saved.
const ENDED_WHILE_THE_LOGIN_IS_SAVED: [Ended; 4] = [
    ("close 2", Asks, Asks, Asks),
    ("save 2", Asks, Asks, Asks),
    ("start 2", Nothing, Nothing, Nothing),
    ("started 2", Nothing, Nothing, Nothing),
];

const ENDED_IN_A_SIGN_IN_BY_HAND: [Ended; 6] = [
    ("check", Nothing, Nothing, Nothing),
    ("save", Nothing, Nothing, Nothing),
    ("start", Stays, Stays, Stays),
    ("wait 2", Stays, Stays, Stays),
    ("save 2", Asks, Asks, Asks),
    ("finish", Nothing, Nothing, Nothing),
];

#[test]
fn the_next_start_repairs_a_switch_that_was_cut_off() {
    for ended in ENDED_IN_A_SWITCH {
        the_app_is_ended(PLAIN, None, ended, |app| app.switch_to("coyote"));
    }
}

#[test]
fn the_next_start_repairs_a_switch_of_a_launcher_without_readable_ids() {
    for ended in ENDED_IN_A_SWITCH_WITH_OWN_IDS {
        the_app_is_ended(OWN_IDS, None, ended, |app| app.switch_to("coyote"));
    }
}

#[test]
fn the_next_start_repairs_a_way_back_that_was_cut_off() {
    for ended in ENDED_ON_THE_WAY_BACK {
        the_app_is_ended(PLAIN, Some("written"), ended, |app| app.switch_to("coyote"));
    }
    for ended in ENDED_ON_THE_WAY_BACK_WITH_OWN_IDS {
        the_app_is_ended(OWN_IDS, Some("written"), ended, |app| {
            app.switch_to("coyote")
        });
    }
}

#[test]
fn the_next_start_repairs_a_sign_in_that_was_cut_off() {
    for ended in ENDED_IN_A_SIGN_IN {
        the_app_is_ended(PLAIN, None, ended, |app| {
            app.sign_in_after(3, "jellyfish");
            app.say_signed_in_after(5);
            add()
        });
    }
    for ended in ENDED_WHILE_THE_LOGIN_IS_SAVED {
        the_app_is_ended(CLOSES, None, ended, |app| {
            app.sign_in_after(3, "jellyfish");
            app.say_signed_in_after(5);
            add()
        });
    }
    for ended in ENDED_IN_A_SIGN_IN_BY_HAND {
        the_app_is_ended(XBOX, None, ended, |app| {
            app.sign_in_after(3, "jellyfish");
            add()
        });
    }
    let cancelled = [
        ("back: close", Asks, Asks, Asks),
        ("back: write after settings.ini", Asks, Asks, Asks),
        ("back: write after login.dat", Stays, Stays, Stays),
        ("back: written", Stays, Stays, Stays),
        ("back: start", Nothing, Nothing, Nothing),
    ];
    for ended in cancelled {
        the_app_is_ended(PLAIN, None, ended, |app| {
            app.cancel_after(3);
            add()
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meanwhile {
    Closed,
    Open,
    Used,
}

fn the_app_is_ended(
    style: Style,
    fails: Option<&str>,
    (moment, closed, open, used): Ended,
    job: impl Fn(&App) -> Request,
) {
    let situations = [
        (Meanwhile::Closed, closed),
        (Meanwhile::Open, open),
        (Meanwhile::Used, used),
    ];
    for (meanwhile, next) in situations {
        for leave_it in [false, true] {
            let case = format!("{style:?}, {fails:?}, {moment}, {meanwhile:?}, leave: {leave_it}");
            let mut before = App::with_two_accounts(style);
            let scene = before.scene();
            if let Some(fails) = fails {
                scene.plan(fails, fail(LOCKED));
            }
            scene.plan(moment, end_app);
            let request = job(&before);
            before.run(request);

            let mut app = App::start(scene.take_copy());
            let scene = app.scene();
            scene.close_launcher();
            scene.pc.pass(Duration::from_secs(60));
            if meanwhile != Meanwhile::Closed {
                scene.open_launcher();
            }
            if meanwhile == Meanwhile::Used {
                let users = ["coyote", "grizzly", "jellyfish"];
                if !users.contains(&scene.state().as_str()) {
                    scene.sign_in("jellyfish");
                }
                scene.close_launcher();
            }
            let found = scene.state();
            // Such a login is saved as a new account later, and never over another one.
            let unnamed = style.own_ids && !scene.data().join("id.txt").exists();

            let first = app.put_back(false);
            match next {
                Nothing => {
                    assert_eq!(first, "nothing", "{case}");
                    assert_eq!(scene.state(), found, "{case}");
                }
                Back => {
                    assert_eq!(first, "put back grizzly", "{case}");
                    assert_eq!(scene.state(), "grizzly", "{case}");
                    assert!(!scene.is_open(), "{case}");
                }
                Stays => {
                    assert_eq!(first, "AlreadySignedIn", "{case}");
                    assert_eq!(found, "grizzly", "{case}");
                    assert_eq!(scene.state(), found, "{case}");
                    assert_eq!(scene.is_open(), meanwhile == Meanwhile::Open, "{case}");
                    assert_eq!(*lock(&scene.moments), ["finish"], "{case}");
                }
                Asks | AsksAndMayLose(_) => {
                    assert_eq!(first, "Interrupted, then PutBack", "{case}");
                    assert_eq!(
                        scene.state(),
                        found,
                        "{case}: nothing changes before the answer"
                    );
                    if leave_it {
                        assert_eq!(app.run(Request::new(Task::LeaveIt)), "nothing", "{case}");
                        assert_eq!(scene.state(), found, "{case}");
                    } else {
                        assert_eq!(app.put_back(true), "put back grizzly", "{case}");
                        let mut expected = "grizzly".to_owned();
                        if next == AsksAndMayLose("grizzly") {
                            expected += ", signed out by the server";
                        }
                        assert_eq!(scene.state(), expected, "{case}");
                        assert!(scene.is_open(), "{case}");
                    }
                }
            }
            app.is_settled(&case);
            let lost = match next {
                AsksAndMayLose(user) if !leave_it || unnamed => vec![user],
                _ => vec![],
            };
            assert_eq!(app.lost_logins(), lost, "{case}");
            if let AsksAndMayLose(user) = next
                && leave_it
                && unnamed
            {
                let accounts = app.jobs.accounts.read().unwrap();
                let new = accounts.of(KEY).iter().find(|a| a.label.is_empty());
                let new = new.expect("a new account").id.clone();
                app.run(app.switch_to(&new));
                assert_eq!(scene.state(), user, "{case}");
            }
        }
    }
}

/// Wherever `write` stops, on the way forward and on the way back, the launcher may name an account
/// only if its whole login is there. The repair believes this name.
#[test]
fn a_half_login_names_nobody() {
    let switch: fn(&App) -> Request = |app| app.switch_to("coyote");
    for style in [PLAIN, OWN_IDS, STEAM, CLOSES] {
        for (fails, job) in [
            (None, switch),
            (Some("written"), switch),
            (None, |_| add()),
            (Some("written"), |_| add()),
        ] {
            let start = || {
                let app = App::with_two_accounts(style);
                app.cancel_after(3);
                if let Some(fails) = fails {
                    app.scene().plan(fails, fail(LOCKED));
                }
                app
            };
            let mut app = start();
            app.run(job(&app));
            let moments = lock(&app.scene().moments).clone();
            // The first `written` fails here, and another round ends the app there.
            let inside = |m: &&String| m.contains("writ") && fails != Some(m.as_str());
            let writes = moments.iter().filter(inside);
            let mut whole = 0;
            for moment in writes.clone() {
                let case = format!("{style:?}, {moment}");
                let mut app = start();
                let scene = app.scene();
                scene.plan(moment, end_app);
                app.run(job(&app));
                let app = App::start(scene.take_copy());
                if let SignedIn::Account(known) = app.launchers[0].signed_in().unwrap() {
                    let user = app.scene().state();
                    assert_eq!(known.id, app.id(&user), "{case}: {user}");
                    whole += 1;
                }
            }
            assert!(whole > 0 && whole < writes.count(), "{style:?}: {whole}");
        }
    }
}

// Every result of a sign-in

/// What the user does while the app waits. The number is the second.
#[derive(Debug, Clone, Copy)]
enum User {
    SignsIn(u64, &'static str),
    SaysSignedIn(u64),
    Cancels(u64),
}
use User::{Cancels, SaysSignedIn, SignsIn};

/// The launcher, the account that is asked for, what the user does, how the job ends, and who is
/// signed in then.
type SignInResult = (
    Style,
    Option<&'static str>,
    &'static [User],
    &'static str,
    &'static str,
);

const CLOSES: Style = Style {
    closes_before_save: true,
    ..PLAIN
};
const STEAM_30_DAYS: Style = Style {
    not_remembered: true,
    ..STEAM
};

#[rustfmt::skip]
const RESULTS_OF_A_SIGN_IN: [SignInResult; 22] = [
    (PLAIN, None, &[SignsIn(3, "jellyfish"), SaysSignedIn(5)], "signed in jellyfish", "jellyfish"),
    (CLOSES, None, &[SignsIn(3, "jellyfish"), SaysSignedIn(5)], "signed in jellyfish", "jellyfish"),
    (STEAM, None, &[SignsIn(3, "jellyfish")], "signed in jellyfish", "jellyfish"),
    (XBOX, None, &[SignsIn(3, "jellyfish")], "signed in jellyfish", "jellyfish"),
    // The user says so before there is a login.
    (PLAIN, None, &[SaysSignedIn(2), SignsIn(4, "jellyfish"), SaysSignedIn(6)], "signed in jellyfish", "jellyfish"),
    (CLOSES, None, &[SaysSignedIn(2), SignsIn(4, "jellyfish"), SaysSignedIn(6)], "signed in jellyfish", "jellyfish"),
    // The account is already saved.
    (PLAIN, None, &[SignsIn(3, "coyote"), SaysSignedIn(5)], "signed in coyote, was saved", "coyote"),
    (PLAIN, None, &[SignsIn(3, "grizzly"), SaysSignedIn(5)], "signed in grizzly, was saved", "grizzly"),
    (STEAM, Some("coyote"), &[SignsIn(3, "coyote")], "signed in coyote, was saved", "coyote"),
    (OWN_IDS, Some("coyote"), &[SignsIn(3, "coyote"), SaysSignedIn(5)], "signed in coyote, was saved", "coyote"),
    (PLAIN, Some("grizzly"), &[SignsIn(3, "grizzly"), SaysSignedIn(5)], "signed in grizzly, was saved", "grizzly"),
    (XBOX, Some("coyote"), &[SignsIn(3, "coyote")], "signed in coyote, was saved", "coyote"),
    // Another account than the one that was asked for.
    (XBOX, Some("coyote"), &[SignsIn(3, "jellyfish")], "signed in jellyfish, instead of coyote", "jellyfish"),
    (PLAIN, Some("coyote"), &[SignsIn(3, "jellyfish"), SaysSignedIn(5)], "signed in jellyfish, instead of coyote", "jellyfish"),
    (STEAM, Some("coyote"), &[SignsIn(3, "grizzly")], "signed in grizzly, was saved, instead of coyote", "grizzly"),
    // Without "Remember me".
    (STEAM_30_DAYS, None, &[SignsIn(3, "jellyfish")], "signed in jellyfish, for 30 days", "jellyfish"),
    // Cancel, also when the user has already signed in or signed out.
    (PLAIN, None, &[Cancels(3)], "Cancelled", "grizzly"),
    (OWN_IDS, Some("coyote"), &[Cancels(3)], "Cancelled", "grizzly"),
    (PLAIN, None, &[SignsIn(2, "jellyfish"), Cancels(3)], "Cancelled", "grizzly"),
    (CLOSES, Some("grizzly"), &[SaysSignedIn(2), Cancels(4)], "Cancelled", "grizzly"),
    (XBOX, None, &[Cancels(3)], "Cancelled", "grizzly"),
    (XBOX, None, &[SignsIn(4, "nobody"), Cancels(6)], "Cancelled", "grizzly"),
];

#[test]
fn every_result_of_a_sign_in() {
    for (style, asked_for, user, ends, signed_in) in RESULTS_OF_A_SIGN_IN {
        for open in [false, true] {
            let case = format!("{style:?}, {asked_for:?}, {user:?}, open: {open}");
            let mut app = App::with_two_accounts(style);
            let scene = app.scene();
            if !open {
                scene.close_launcher();
            }
            for act in user {
                match *act {
                    SignsIn(at, "nobody") => app.later(at, Scene::sign_out),
                    SignsIn(at, user) => app.sign_in_after(at, user),
                    SaysSignedIn(at) => app.say_signed_in_after(at),
                    Cancels(at) => app.cancel_after(at),
                }
            }
            let request = asked_for.map_or(add(), |user| app.sign_in_to(user));
            assert_eq!(app.run(request), ends, "{case}");
            assert_eq!(scene.state(), signed_in, "{case}");
            app.is_settled(&case);
            let too_early = matches!(user, [SaysSignedIn(_), ..]);
            let no_login = lock(&scene.steps).contains(&Step::NoLoginYet);
            assert_eq!(no_login, too_early, "{case}");
            if ends != "Cancelled" {
                assert!(scene.is_open(), "{case}");
            } else if !style.like_xbox {
                assert_eq!(scene.is_open(), open, "{case}: open as before");
            }
            assert_eq!(app.lost_logins(), [""; 0], "{case}");
        }
    }
}

#[test]
fn a_new_account_without_a_readable_id_gets_one() {
    let mut app = App::with_two_accounts(OWN_IDS);
    app.sign_in_after(3, "jellyfish");
    app.say_signed_in_after(5);
    let ends = app.run(add());
    assert!(
        ends.starts_with("signed in ") && !ends.contains("was saved"),
        "{ends}"
    );
    let new = ends["signed in ".len()..].to_owned();
    for user in ["coyote", "grizzly"] {
        app.run(app.switch_to(user));
        assert_eq!(app.scene().state(), user);
    }
    app.run(app.switch_to(&new));
    assert_eq!(app.scene().state(), "jellyfish");
}

#[test]
fn a_sign_in_that_cannot_be_read_yet_is_not_saved() {
    let mut app = App::with_two_accounts(PLAIN);
    app.sign_in_after(2, "jellyfish");
    app.later(3, Scene::make_unreadable);
    app.say_signed_in_after(4);
    app.sign_in_after(6, "jellyfish");
    app.say_signed_in_after(8);
    assert_eq!(app.run(add()), "signed in jellyfish");
    assert!(lock(&app.scene().steps).contains(&Step::NoLoginYet));
    assert_eq!(app.lost_logins(), [""; 0]);
}

/// The app cannot sign anybody out of the Xbox app, so it leaves the new account there.
#[test]
fn cancel_in_the_xbox_app_ends_also_if_nobody_was_signed_in() {
    let mut app = App::with_two_accounts(XBOX);
    let scene = app.scene();
    scene.sign_out();
    scene.plan("wait 2", |scene| {
        scene.sign_in("jellyfish");
        scene.cancel.store(true, Ordering::SeqCst);
        fail(LOCKED)(scene)
    });
    assert_eq!(app.run(add()), "Cancelled");
    assert_eq!(scene.state(), "jellyfish");
    app.is_settled("nobody before");
}

#[test]
fn an_account_that_only_steam_knows_is_listed_when_it_is_used() {
    let mut app = App::with_two_accounts(STEAM);
    let scene = app.scene();
    scene.sign_in("jellyfish");
    scene.sign_in("grizzly");
    let listed = |app: &App| app.jobs.accounts.read().unwrap().of(KEY).len();
    let mut request = app.switch_to("jellyfish");
    assert_eq!(app.run(request.clone()), "LoginUnusable");
    assert_eq!(listed(&app), 2);
    request.answers.agree(Problem::LoginUnusable);
    app.sign_in_after(3, "jellyfish");
    assert_eq!(app.run(request), "signed in jellyfish");
    assert_eq!(listed(&app), 3);
}

#[test]
fn cancel_while_the_launcher_updates_changes_nothing() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("close", |scene| {
        scene.cancel.store(true, Ordering::SeqCst);
        Ok(())
    });
    assert_eq!(app.run(app.switch_to("coyote")), "Cancelled");
    assert_eq!(scene.state(), "grizzly");
    assert!(scene.is_open());
    app.is_settled("cancel in step 2");
    assert_eq!(app.lost_logins(), [""; 0]);
}

#[test]
fn a_refused_login_leads_to_a_new_sign_in() {
    for signs_in in [true, false] {
        let mut app = App::with_two_accounts(STEAM);
        let scene = app.scene();
        scene.end_login("coyote");
        if signs_in {
            app.sign_in_after(20, "coyote");
        } else {
            app.cancel_after(20);
        }
        let ends = app.run(app.switch_to("coyote"));
        let steps = lock(&scene.steps).clone();
        assert!(steps.contains(&Step::WaitingForSignIn), "{steps:?}");
        app.is_settled("refused");
        if signs_in {
            assert_eq!(ends, "signed in coyote, was saved");
            assert_eq!(scene.state(), "coyote");
            assert_eq!(app.lost_logins(), [""; 0]);
        } else {
            assert_eq!(ends, "Cancelled");
            assert_eq!(scene.state(), "grizzly");
        }
    }
}

#[test]
fn the_app_is_ended_while_a_refused_login_waits_for_the_user() {
    let mut app = App::with_two_accounts(STEAM);
    let scene = app.scene();
    scene.end_login("coyote");
    app.cancel_after(20);
    scene.plan("wait 3", end_app);
    app.run(app.switch_to("coyote"));
    let mut app = App::start(scene.take_copy());
    assert_eq!(app.put_back(false), "Interrupted, then PutBack");
    assert_eq!(app.put_back(true), "put back grizzly");
    assert_eq!(app.scene().state(), "grizzly");
    app.is_settled("refused, ended");
    // Its login had ended before the switch.
    app.cancel_after(20);
    assert_eq!(app.run(app.switch_to("coyote")), "Cancelled");
    assert_eq!(app.scene().state(), "grizzly");
}

#[test]
fn a_damaged_saved_login_is_noticed_before_anything_changes() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    let accounts = app.jobs.accounts.read().unwrap();
    let file = accounts.find(KEY, "coyote").unwrap().file.clone();
    app.jobs.vault.remove(KEY, &file).unwrap();

    let mut request = app.switch_to("coyote");
    assert_eq!(app.run(request.clone()), "LoginUnusable");
    assert_eq!(*lock(&scene.moments), ["check", "finish"]);
    assert_eq!(scene.state(), "grizzly");
    assert!(scene.is_open());

    // The right button is "Sign in".
    request.answers.agree(Problem::LoginUnusable);
    app.sign_in_after(3, "coyote");
    app.say_signed_in_after(5);
    assert_eq!(app.run(request), "signed in coyote, was saved");
    assert_eq!(app.lost_logins(), [""; 0]);
}

// Who is signed in before the switch

#[test]
fn after_a_failure_nobody_is_signed_in_if_nobody_was() {
    for (moment, ends, signed_in) in FAILURES_OF_A_SWITCH {
        let mut app = App::with_two_accounts(PLAIN);
        let scene = app.scene();
        // Grizzly's login is saved first, as every switch does it.
        app.run(app.switch_to("coyote"));
        app.run(app.switch_to("grizzly"));
        app.run(app.switch_to("coyote"));
        scene.close_launcher();
        scene.sign_out();
        scene.plan(moment, fail(LOCKED));
        let ends = ends.replace("coyote", "grizzly");
        let left = if signed_in == "coyote" {
            "grizzly"
        } else {
            "nobody"
        };
        let request = app.switch_to("grizzly");
        if ["save", "saved"].contains(&moment) {
            // There is nothing to save, so these moments never come.
            assert_eq!(app.run(request), "switched to grizzly", "{moment}");
            continue;
        }
        assert_eq!(app.run(request), ends, "{moment}");
        assert_eq!(scene.state(), left, "{moment}");
        app.is_settled(moment);
    }
}

#[test]
fn a_cut_off_switch_puts_nobody_back_if_nobody_was_signed_in() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.close_launcher();
    scene.sign_out();
    scene.plan("written", end_app);
    app.run(app.switch_to("coyote"));
    let mut app = App::start(scene.take_copy());
    assert_eq!(app.scene().state(), "coyote");
    assert_eq!(app.put_back(false), "put back nobody");
    assert_eq!(app.scene().state(), "nobody");
    app.is_settled("nobody");
}

#[test]
fn an_account_that_cannot_be_read_is_given_up_only_after_a_question() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.make_unreadable();
    let mut request = app.switch_to("coyote");
    assert_eq!(app.run(request.clone()), "SignedInUnreadable");
    assert_eq!(*lock(&scene.moments), ["finish"]);
    assert!(scene.is_open());

    // If the switch fails then, this login is lost, and the app says so.
    request.answers.agree(Problem::SignedInUnreadable);
    scene.plan("write after settings.ini", fail(LOCKED));
    assert_eq!(app.run(request.clone()), "PreviousNotPutBack");
    assert_eq!(scene.state(), "nobody");
    app.is_settled("unreadable");

    assert_eq!(app.run(request), "switched to coyote");
    assert_eq!(scene.state(), "coyote");
}

#[test]
fn an_unknown_account_is_saved_before_the_switch() {
    for style in [PLAIN, STEAM, OWN_IDS, XBOX] {
        let mut app = App::with_two_accounts(style);
        let scene = app.scene();
        app.run(app.switch_to("coyote"));
        // The user signs out and in again without the app.
        scene.sign_out();
        scene.sign_in("jellyfish");
        assert_eq!(app.run(app.switch_to("grizzly")), "switched to grizzly");
        let accounts = app.jobs.accounts.read().unwrap();
        let [_, _, new] = accounts.of(KEY) else {
            panic!("{style:?}: {accounts:?}");
        };
        app.run(app.switch_to(&new.id));
        assert_eq!(scene.state(), "jellyfish", "{style:?}");
        app.is_settled("unknown account");
    }
}

#[test]
fn an_account_that_was_there_before_the_app_was_used_as_well() {
    let app = App::with_two_accounts(PLAIN);
    let accounts = app.jobs.accounts.read().unwrap();
    let used = |user: &str| {
        accounts
            .find(KEY, &app.id(user))
            .unwrap()
            .last_used
            .is_some()
    };
    assert!(used("grizzly") && used("coyote"), "{accounts:?}");
}

#[test]
fn a_switch_to_the_signed_in_account_keeps_its_newest_login() {
    let mut app = App::with_two_accounts(PLAIN);
    assert_eq!(app.run(app.switch_to("grizzly")), "switched to grizzly");
    assert_eq!(app.scene().state(), "grizzly");
    assert_eq!(app.lost_logins(), [""; 0]);
}

// What stands in the way

#[test]
fn a_launcher_that_starts_again_in_between_does_not_mix_two_logins() {
    // The launcher uses the login that it finds at its start. If the app then writes another one,
    // the used one needs a new sign-in.
    let cases = [
        ("closed", "SwitchFailed", "grizzly", ""),
        ("saved", "SwitchFailed", "grizzly", ""),
        ("write after settings.ini", "SwitchFailed", "grizzly", ""),
        ("write after login.dat", "SwitchFailed", "grizzly", "coyote"),
        ("written", "SwitchFailed", "grizzly", "coyote"),
        ("start", "switched to coyote", "coyote", ""),
    ];
    for (moment, ends, signed_in, lost) in cases {
        let mut app = App::with_two_accounts(PLAIN);
        let scene = app.scene();
        scene.plan(moment, launcher_starts);
        assert_eq!(app.run(app.switch_to("coyote")), ends, "{moment}");
        assert_eq!(scene.state(), signed_in, "{moment}");
        app.is_settled(moment);
        let lost: Vec<_> = Some(lost).filter(|l| !l.is_empty()).into_iter().collect();
        assert_eq!(app.lost_logins(), lost, "{moment}");
    }

    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.plan("written", fail(LOCKED));
    scene.plan("back: closed", launcher_starts);
    assert_eq!(app.run(app.switch_to("coyote")), "SwitchFailed");
    assert_eq!(scene.state(), "grizzly");
    // It is closed again before the login is written.
    let writes = lock(&scene.moments)
        .iter()
        .filter(|m| *m == "back: write")
        .count();
    assert_eq!(writes, 1);
}

#[test]
fn a_launcher_of_another_windows_user_stays_open() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    open_for_other_user(&scene);
    assert_eq!(app.run(app.switch_to("coyote")), "OpenForOtherUser");
    assert_eq!(app.run(add()), "OpenForOtherUser");
    assert_eq!(*lock(&scene.moments), ["check", "finish"]);
    assert_eq!(scene.state(), "grizzly");
    app.is_settled("another user");
    scene.close_launcher();
    assert!(!scene.is_open());
}

#[test]
fn a_full_disk_costs_no_login() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.pc.set_free_space(10);
    assert_eq!(app.run(app.switch_to("coyote")), "DiskFull");
    assert_eq!(*lock(&scene.moments), ["check", "finish"]);
    scene.pc.set_free_space(1 << 30);
    // Another program fills it after the check.
    for moment in ["save", "saved", "write after settings.ini", "written"] {
        scene.plan(moment, fail(DISK_FULL));
        assert_eq!(app.run(app.switch_to("coyote")), "SwitchFailed", "{moment}");
        assert_eq!(scene.state(), "grizzly", "{moment}");
    }
    app.is_settled("full disk");
    assert_eq!(app.lost_logins(), [""; 0]);
}

#[test]
fn a_refused_file_leads_to_the_question_for_administrator_rights() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    // The user is no administrator, or already uses the rights, or could get them.
    let rights = [
        (false, true, "NeedsAdministrator"),
        (true, true, "SwitchFailed"),
        (false, false, "SwitchFailed"),
    ];
    for (elevated, can_elevate, ends) in rights {
        scene.pc.set_rights(elevated, can_elevate);
        scene.plan("write after settings.ini", fail(ACCESS_DENIED));
        assert_eq!(app.run(app.switch_to("coyote")), ends);
        assert_eq!(scene.state(), "grizzly");
        app.is_settled(ends);
    }
}

#[test]
fn a_launcher_cannot_ask_for_rights_that_the_app_already_has() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    for (elevated, ends) in [(false, "NeedsAdministrator"), (true, "SwitchFailed")] {
        scene.pc.set_rights(elevated, true);
        scene.plan("write", stop_with(Problem::NeedsAdministrator));
        assert_eq!(app.run(app.switch_to("coyote")), ends);
        assert_eq!(scene.state(), "grizzly");
    }
}

/// A real lock instead of a made-up error. Linux has no such locks.
#[cfg(windows)]
#[test]
fn a_file_that_is_really_locked_costs_no_login() {
    use std::os::windows::fs::OpenOptionsExt;

    for (from, to) in [("save", "start"), ("write", "back: close 2")] {
        let mut app = App::with_two_accounts(PLAIN);
        let scene = app.scene();
        let held = Arc::new(Mutex::new(None));
        let release = held.clone();
        scene.plan(from, move |scene| {
            let mut open = fs::OpenOptions::new();
            let file = open.read(true).share_mode(0);
            *held.lock().unwrap() = Some(file.open(scene.data().join("login.dat")).unwrap());
            Ok(())
        });
        scene.plan(to, move |_| {
            *release.lock().unwrap() = None;
            Ok(())
        });
        assert_eq!(app.run(app.switch_to("coyote")), "SwitchFailed", "{from}");
        assert_eq!(scene.state(), "grizzly", "{from}");
        app.is_settled(from);
        assert_eq!(app.lost_logins(), [""; 0], "{from}");
    }
}

// The jobs around the switch

#[test]
fn only_one_job_runs_on_the_whole_pc() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    scene.pc.set_job_elsewhere(true);
    assert_eq!(app.run(app.switch_to("coyote")), "BusyForOtherUser");
    assert!(lock(&scene.moments).is_empty());
    scene.pc.set_job_elsewhere(false);
    assert_eq!(app.run(app.switch_to("coyote")), "switched to coyote");
}

#[test]
fn a_damaged_note_changes_nothing_by_itself() {
    let mut app = App::with_two_accounts(PLAIN);
    let scene = app.scene();
    let note = scene.app().join("switch.json");
    fs::write(&note, "{").unwrap();
    assert_eq!(app.put_back(false), "Interrupted, then PutBack");
    assert_eq!(
        app.run(app.switch_to("coyote")),
        "Interrupted, then PutBack"
    );
    assert!(note.exists());
    assert_eq!(app.put_back(true), "PreviousNotPutBack");
    // A service can still be stopped.
    assert_eq!(*lock(&scene.moments), ["finish"]);
    fs::write(&note, "{").unwrap();
    assert_eq!(app.run(Request::new(Task::LeaveIt)), "nothing");
    app.is_settled("damaged note");
    assert_eq!(app.lost_logins(), [""; 0]);

    // It stays for the newer version that has written it.
    fs::write(&note, r#"{"version": 2}"#).unwrap();
    assert_eq!(app.put_back(true), "DataFromNewerVersion");
    assert!(note.exists());
}

#[test]
fn unencrypted_files_of_a_cut_off_job_are_deleted() {
    let mut app = App::with_two_accounts(PLAIN);
    let left = app.scene().app().join("Vault/work/left");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("login.dat"), "coyote 1").unwrap();
    app.put_back(false);
    assert!(!left.exists());
}

#[test]
fn a_removed_account_is_gone_and_the_signed_in_one_stays() {
    let remove = |user: &str| {
        Request::new(Task::Remove {
            launcher: KEY.into(),
            account: user.into(),
        })
    };
    let users = |app: &App| {
        let accounts = app.jobs.accounts.read().unwrap();
        let ids: Vec<_> = accounts.of(KEY).iter().map(|a| a.id.clone()).collect();
        ids
    };
    let mut app = App::with_two_accounts(PLAIN);
    let accounts = app.jobs.accounts.read().unwrap();
    let coyote = accounts.find(KEY, "coyote").unwrap().clone();
    let picture = app.jobs.picture(KEY, &coyote.file, true);
    fs::create_dir_all(picture.parent().unwrap()).unwrap();
    fs::write(&picture, "png").unwrap();
    app.run(remove("grizzly"));
    assert_eq!(users(&app), ["coyote", "grizzly"]);
    assert_eq!(app.run(remove("coyote")), "nothing");
    assert_eq!(users(&app), ["grizzly"]);
    assert!(app.jobs.vault.check(KEY, &coyote.file).is_err());
    assert!(!picture.exists());

    // Steam would write the account into its files again while it is open.
    let mut app = App::with_two_accounts(STEAM);
    let accounts = app.jobs.accounts.read().unwrap();
    let file = &accounts.find(KEY, "coyote").unwrap().file;
    let picture = app.jobs.picture(KEY, file, true);
    fs::create_dir_all(picture.parent().unwrap()).unwrap();
    fs::write(&picture, "png").unwrap();
    app.run(remove("coyote"));
    assert!(picture.exists());
    let accounts = app.jobs.accounts.read().unwrap();
    let removed = accounts.of(KEY).iter().find(|a| a.id == "coyote").unwrap();
    assert!(removed.removed_at.is_some());
    let shown = app.jobs.list(&*app.launchers[0]).unwrap();
    assert!(shown.iter().all(|row| row.account.id != "coyote"));
}

#[test]
fn only_a_confirmed_switch_counts_for_the_average_time() {
    let mut app = App::with_two_accounts(STEAM);
    let stats = |app: &App| {
        let accounts = app.jobs.accounts.read().unwrap();
        let (_, saved) = accounts.launchers().next().unwrap();
        (saved.switches, saved.average())
    };
    app.jobs
        .settings
        .change(|s: &mut Settings| s.stats = true)
        .unwrap();
    assert_eq!(app.run(app.switch_to("coyote")), "switched to coyote");
    assert_eq!(stats(&app), (1, Some(Duration::from_secs(5))));
    app.scene().plan("confirm", fail(LOCKED));
    let ends = app.run(app.switch_to("grizzly"));
    assert_eq!(ends, "switched to grizzly, not confirmed");
    assert_eq!(stats(&app).0, 1);
    app.jobs
        .settings
        .change(|s: &mut Settings| s.stats = false)
        .unwrap();
    assert_eq!(app.run(app.switch_to("coyote")), "switched to coyote");
    assert_eq!(stats(&app).0, 1);
}

#[test]
fn a_job_for_the_administrator_copy_runs_once_and_not_too_late() {
    let app = App::with_two_accounts(PLAIN);
    let pc = &app.scene().pc;
    let mut request = app.switch_to("coyote");
    request.answers.agree(Problem::NeedsAdministrator);
    let pending = app.scene().app().join("pending.json");

    app.jobs.hand_over(&request).unwrap();
    pc.pass(Duration::from_secs(120));
    assert_eq!(app.jobs.take_pending().unwrap(), Some(request.clone()));
    assert_eq!(app.jobs.take_pending().unwrap(), None);

    app.jobs.hand_over(&request).unwrap();
    pc.pass(Duration::from_secs(121));
    assert_eq!(app.jobs.take_pending().unwrap(), None);
    assert!(!pending.exists());

    app.jobs.hand_over(&request).unwrap();
    let other = fs::read_to_string(&pending)
        .unwrap()
        .replace("-1001", "-1002");
    fs::write(&pending, other).unwrap();
    assert_eq!(app.jobs.take_pending().unwrap(), None);

    // A clock that was set back, and another version of the app.
    pc.pass(Duration::from_secs(60));
    app.jobs.hand_over(&request).unwrap();
    let text = fs::read_to_string(&pending).unwrap();
    for (from, to) in [("2026-", "2027-"), ("\"version\": 1", "\"version\": 2")] {
        assert!(text.contains(from));
        fs::write(&pending, text.replace(from, to)).unwrap();
        assert_eq!(app.jobs.take_pending().unwrap(), None, "{to}");
    }

    // The user says no, or the Windows account has no such rights.
    pc.before(Call::RestartAsAdministrator, |_| {
        Err(Problem::AdministratorRefused.into())
    });
    let refused = app.jobs.hand_over(&request);
    assert!(matches!(
        refused,
        Err(Error::Problem(Problem::AdministratorRefused))
    ));
    assert!(!pending.exists());
    pc.set_rights(false, false);
    let refused = app.jobs.hand_over(&request);
    assert!(matches!(
        refused,
        Err(Error::Problem(Problem::NotAnAdministrator))
    ));
}

#[test]
fn the_log_names_no_account() {
    let mut app = App::with_two_accounts(PLAIN);
    app.scene().plan("written", fail(LOCKED));
    app.run(app.switch_to("coyote"));
    let logs = fs::read_dir(app.scene().app().join("Logs")).unwrap();
    let text: String = logs
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    assert!(text.contains("GoingBack"), "{text}");
    for secret in ["coyote", "grizzly", "Users", "login.dat"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}
