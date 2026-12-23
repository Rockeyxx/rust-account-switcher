//! The Xbox app and the Microsoft Store: switching, adding, the way back and the note of the job.
//! They are independent, so every test looks at the account of the other launcher too.
//!
//! Every call that changes something on the PC fails once, crashes once, and is the last one before
//! the app is ended once.

#[path = "shared/log_sample.rs"]
mod log_sample;
#[path = "microsoft/pc.rs"]
mod pc;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pc::{ADDRESSES, COYOTE, GAMING_AUTH, GRIZZLY, JELLYFISH, Pc, SERVICE, STORE, User, key, lock};
use raswitcher_core::error::{Error, Problem};
use raswitcher_core::jobs::{Jobs, Request, Task};
use raswitcher_core::launcher::{Known, Launcher, SignedIn};
use raswitcher_core::microsoft::{STORE_APP, Store, XBOX_APP, Xbox, gaming_services};
use raswitcher_core::os::fake::{Call, Changed, Closing, Running};
use raswitcher_core::os::{Clock, Owner, Programs, Registry, Screen, ServiceState, Value};
use raswitcher_core::switch::{Again, Done, Stopped};

const XBOX: &str = "Xbox";
const MICROSOFT_STORE: &str = "Microsoft Store";
const ACCESS_DENIED: i32 = if cfg!(windows) { 5 } else { 13 };
/// An error that nothing else is known about.
const ODD: i32 = 87;

/// The calls with which the app changes something.
const CHANGES: [Call; 6] = [
    Call::Close,
    Call::SetValue,
    Call::DeleteValue,
    Call::StopService,
    Call::StartService,
    Call::OpenPackage,
];

/// The app after a start.
struct App {
    pc: Arc<Pc>,
    jobs: Jobs,
    launchers: Vec<Box<dyn Launcher>>,
}

impl App {
    fn start(pc: Arc<Pc>) -> Self {
        let folder = pc.app_folder();
        Self {
            jobs: Jobs::new(&folder, pc.fake.clone()),
            launchers: vec![
                Box::new(Xbox::new(pc.fake.clone())),
                Box::new(Store::new(pc.fake.clone(), &folder)),
            ],
            pc,
        }
    }

    /// Grizzly is signed in to both launchers, and Coyote is saved in both.
    fn new() -> Self {
        let app = Self::start(Pc::new());
        let save = |accounts: &mut raswitcher_core::accounts::Accounts| {
            for user in [&GRIZZLY, &COYOTE] {
                for (launcher, id, puid) in [
                    (XBOX, user.xuid.to_string(), user.puid),
                    (MICROSOFT_STORE, user.puid.into(), ""),
                ] {
                    let known = Known {
                        id,
                        puid: puid.into(),
                        name: user.name.into(),
                        ..Known::default()
                    };
                    accounts.login_saved(launcher, &known, user.name);
                }
            }
        };
        app.jobs.accounts.change(save).unwrap();
        app
    }

    fn with_open(apps: &[&str]) -> Self {
        let app = Self::new();
        for open in apps {
            app.pc.open(open);
        }
        app
    }

    /// Does a job, and says in a few words how it has ended.
    fn run(&mut self, request: &Request) -> String {
        let pc = self.pc.clone();
        lock(&pc.steps).clear();
        pc.cancel.store(false, Ordering::SeqCst);
        pc.after(3600, |pc| pc.cancel.store(true, Ordering::SeqCst));
        let begin = pc.fake.now();
        let result = self.jobs.run(&mut self.launchers, request, &*pc);
        let took = pc.fake.now() - begin;
        assert!(took.whole_seconds() < 3600, "waits without an end");
        in_words(&result)
    }

    fn put_back(&mut self) -> String {
        let mut request = Request::new(Task::PutBack);
        request.answers.agree(Problem::Interrupted);
        self.run(&request)
    }

    fn signed_in(&self, launcher: &str) -> String {
        match launcher {
            XBOX => self.pc.xbox(),
            _ => self.pc.store(),
        }
    }
}

fn other(launcher: &str) -> &'static str {
    if launcher == XBOX {
        MICROSOFT_STORE
    } else {
        XBOX
    }
}

fn app_of(launcher: &str) -> &'static str {
    if launcher == XBOX {
        XBOX_APP
    } else {
        STORE_APP
    }
}

fn id(launcher: &str, user: &User) -> String {
    if launcher == XBOX {
        user.xuid.to_string()
    } else {
        user.puid.into()
    }
}

fn switch(launcher: &str, user: &User) -> Request {
    Request::new(Task::Switch {
        launcher: launcher.into(),
        account: id(launcher, user),
        wish: None,
    })
}

fn sign_in(launcher: &str, user: &User) -> Request {
    Request::new(Task::SignIn {
        launcher: launcher.into(),
        account: id(launcher, user),
    })
}

fn add(launcher: &str) -> Request {
    Request::new(Task::Add {
        launcher: launcher.into(),
    })
}

fn in_words(result: &Result<Done, Stopped>) -> String {
    let user = |account: &raswitcher_core::accounts::Account| account.shown_name().to_owned();
    match result {
        Ok(Done::Switched {
            account, confirmed, ..
        }) => {
            let sure = if *confirmed { "" } else { ", not confirmed" };
            format!("switched to {}{sure}", user(account))
        }
        Ok(Done::SignedIn {
            account,
            was_saved,
            instead_of,
            ..
        }) => {
            let saved = if *was_saved { ", was saved" } else { "" };
            let instead = instead_of.as_ref().map(|asked| user(asked));
            let instead = instead.map_or(String::new(), |asked| format!(", instead of {asked}"));
            format!("signed in {}{saved}{instead}", user(account))
        }
        Ok(Done::PutBack(account)) => {
            format!(
                "put back {}",
                account.as_ref().map_or("nobody".into(), user)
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

/// What has to be true after every job, whatever happened in it.
#[track_caller]
fn the_other_is_untouched(app: &App, launcher: &str, case: &str) {
    let pc = &app.pc;
    assert!(pc.service_runs(), "{case}: the service stands still");
    assert_eq!(
        app.signed_in(other(launcher)),
        "Grizzly",
        "{case}: the other"
    );
    if launcher == MICROSOFT_STORE {
        // The Xbox app was found signed out only after it was opened again.
        assert_eq!(pc.xbox_after_opening(), "Grizzly", "{case}: opened again");
    }
    let other_value = pc.fake.value(&key(STORE), "Other").unwrap();
    assert_eq!(other_value, Some(Value::Dword(7)), "{case}");
}

// Switching

#[test]
fn both_switch_there_and_back_and_the_other_stays() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for open in [&[][..], &[XBOX_APP], &[STORE_APP], &[XBOX_APP, STORE_APP]] {
            let mut app = App::with_open(open);
            for user in [&COYOTE, &GRIZZLY, &COYOTE] {
                let case = format!("{launcher} to {}, open: {open:?}", user.name);
                let begin = app.pc.fake.now();
                let done = app.run(&switch(launcher, user));
                assert_eq!(done, format!("switched to {}", user.name), "{case}");
                assert_eq!(app.signed_in(launcher), user.name, "{case}");
                the_other_is_untouched(&app, launcher, &case);
                assert!(!app.pc.note(), "{case}");
                assert!(app.pc.is_open(app_of(launcher)), "{case}");
                let other = app_of(other(launcher));
                assert_eq!(
                    app.pc.is_open(other),
                    open.contains(&other),
                    "{case}: the other"
                );
                // The app's own waits. The start of the real apps comes on top.
                assert!((app.pc.fake.now() - begin).whole_seconds() <= 5, "{case}");
            }
        }
    }
}

/// The two values come right before the service stops, so the app does not have to know them.
#[test]
fn a_store_switch_keeps_a_profile_that_the_app_does_not_know() {
    let mut app = App::with_open(&[XBOX_APP]);
    let auth = key(GAMING_AUTH);
    app.pc.xbox_signs_in(&JELLYFISH);
    app.pc
        .set(&auth, "AccountIdV1", Value::Text("00aa00000000000c".into()));
    let before = app.pc.fake.values(&auth).unwrap();
    assert_eq!(
        app.run(&switch(MICROSOFT_STORE, &COYOTE)),
        "switched to Coyote"
    );
    assert_eq!(app.pc.fake.values(&auth).unwrap(), before);
    assert_eq!(app.pc.store(), "Coyote");
    let accounts = app.jobs.accounts.read().unwrap();
    assert_eq!(accounts.of(XBOX).len(), 2, "it is not added to the list");
}

/// Without a profile there is nothing to protect, so only the value of the Store changes.
#[test]
fn without_an_xbox_profile_only_the_store_is_touched() {
    for (what, installed) in [("signed out", true), ("missing", false)] {
        let pc = Pc::new();
        pc.xbox_signs_out();
        if installed {
            pc.open(XBOX_APP);
        } else {
            pc.fake.remove_package(XBOX_APP);
        }
        pc.fake
            .before(Call::StopService, |_| panic!("the service is not needed"));
        let mut app = App::start(pc);
        // Coyote is not saved yet, but Windows knows the account.
        assert_eq!(
            app.run(&switch(MICROSOFT_STORE, &COYOTE)),
            "switched to coyote@example.com",
            "{what}"
        );
        assert_eq!(
            (app.pc.store(), app.pc.xbox()),
            ("Coyote".into(), "nobody".into())
        );
        assert_eq!(
            app.pc.is_open(XBOX_APP),
            installed,
            "{what}: it is left alone"
        );
    }
}

#[test]
fn an_unknown_previous_account_is_saved_before_the_switch() {
    let mut app = App::new();
    app.pc.xbox_signs_in(&JELLYFISH);
    assert_eq!(app.run(&switch(XBOX, &COYOTE)), "switched to Coyote");
    let accounts = app.jobs.accounts.read().unwrap();
    let saved = accounts.find(XBOX, "1003").unwrap();
    assert_eq!(
        (&*saved.puid, &*saved.name, &*saved.login),
        (JELLYFISH.puid, "Jellyfish", "jellyfish@example.com")
    );
    assert_eq!(app.run(&switch(XBOX, &JELLYFISH)), "switched to Jellyfish");
    assert_eq!(app.pc.xbox(), "Jellyfish");
}

#[test]
fn an_account_with_two_addresses_is_one_account() {
    let app = App::new();
    let store = &app.launchers[1];
    let known = |launcher: &dyn Launcher| -> Vec<(String, String)> {
        let accounts = launcher.accounts().unwrap().into_iter();
        accounts.map(|known| (known.id, known.login)).collect()
    };
    let all = |grizzly: &str| {
        [
            (GRIZZLY.puid.to_owned(), grizzly.to_owned()),
            (COYOTE.puid.into(), "coyote@example.com".into()),
            (JELLYFISH.puid.into(), "jellyfish@example.com".into()),
        ]
    };
    // The one that the Xbox app shows, and otherwise the first one.
    assert_eq!(known(&**store), all("grizzly@example.com"));
    app.pc.xbox_signs_out();
    assert_eq!(known(&**store), all("a.grizzly@example.com"));
    // An address without an ID is no account.
    app.pc.set(
        &key(&format!(r"{ADDRESSES}\none@example.com")),
        "puid",
        Value::Text(String::new()),
    );
    assert_eq!(known(&**store).len(), 3);
    assert_eq!(app.launchers[0].accounts().unwrap(), []);
}

#[test]
fn a_launcher_that_is_not_installed_is_not_found() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::new();
        app.pc.fake.remove_package(app_of(launcher));
        assert_eq!(app.run(&switch(launcher, &COYOTE)), "LauncherNotFound");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

#[test]
fn an_account_that_windows_has_forgotten_needs_a_new_sign_in() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::with_open(&[XBOX_APP, STORE_APP]);
        let address = key(&format!(r"{ADDRESSES}\coyote@example.com"));
        app.pc
            .by_itself(|| app.pc.fake.delete_key(&address).unwrap());
        let mut request = switch(launcher, &COYOTE);
        assert_eq!(app.run(&request), "AccountUnknownToWindows");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        the_other_is_untouched(&app, launcher, launcher);

        request.answers.agree(Problem::AccountUnknownToWindows);
        app.pc
            .after(3, move |pc| user_signs_in(pc, launcher, &COYOTE));
        assert_eq!(app.run(&request), "signed in Coyote, was saved");
        assert_eq!(app.signed_in(launcher), "Coyote");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

fn user_signs_in(pc: &Pc, launcher: &str, user: &User) {
    if launcher == XBOX {
        pc.xbox_signs_in(user);
    } else {
        pc.store_signs_in(user);
    }
}

// Games and programs

#[test]
fn nothing_is_switched_while_a_game_from_the_xbox_app_runs() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for request in [switch(launcher, &COYOTE), add(launcher)] {
            for owner in [Owner::User, Owner::OtherUser] {
                let mut app = App::with_open(&[XBOX_APP, STORE_APP]);
                app.pc.fake.run(Running {
                    owner,
                    ..Running::new("/games/XboxGames/Example/Content/game.exe")
                });
                let before = app.pc.fake.registry();
                assert_eq!(app.run(&request), "XboxGameRuns");
                assert_eq!(app.pc.fake.registry(), before);
                assert!(app.pc.is_open(XBOX_APP) && app.pc.is_open(STORE_APP));
                app.pc.fake.end("game.exe");
                assert_eq!(app.run(&switch(launcher, &COYOTE)), "switched to Coyote");
                the_other_is_untouched(&app, launcher, launcher);
            }
        }
    }
}

/// It starts after the check, so the service must not stop under it.
#[test]
fn a_game_that_starts_during_the_switch_keeps_its_service() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::with_open(&[XBOX_APP, STORE_APP]);
        app.pc.fake.before(Call::Close, |fake| {
            fake.run(Running::new("/games/XboxGames/Example/Content/game.exe"));
            Ok(())
        });
        app.pc
            .fake
            .before(Call::StopService, |_| panic!("the game needs it"));
        assert_eq!(app.run(&switch(launcher, &COYOTE)), "XboxGameRuns");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        the_other_is_untouched(&app, launcher, launcher);
        assert!(!app.pc.note());
        assert!(app.pc.is_open(XBOX_APP) && app.pc.is_open(STORE_APP));
    }
}

#[test]
fn a_full_screen_is_asked_about_and_an_elevated_app_needs_rights() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::new();
        app.pc.fake.set_screen(Screen::Full, Duration::ZERO);
        let mut request = switch(launcher, &COYOTE);
        assert_eq!(app.run(&request), "FullScreen");
        request.answers.agree(Problem::FullScreen);
        assert_eq!(app.run(&request), "switched to Coyote");

        let mut app = App::new();
        app.pc.fake.run(Running {
            elevated: true,
            package: Some(XBOX_APP.into()),
            ..Running::new("/xbox/admin.exe")
        });
        assert_eq!(app.run(&switch(launcher, &COYOTE)), "RunsAsAdministrator");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

/// The parts of the Xbox app start each other again.
#[test]
fn the_xbox_app_is_closed_until_all_of_its_parts_are_gone() {
    let mut app = App::with_open(&[XBOX_APP]);
    let helper = || Running {
        package: Some(XBOX_APP.into()),
        ..Running::new("/xbox/helper.exe")
    };
    let mut comes_back = 2;
    app.pc.fake.before(Call::Close, move |fake| {
        if comes_back > 0 {
            comes_back -= 1;
            fake.after(Duration::from_secs(1), move |fake| {
                fake.run(helper());
            });
        }
        Ok(())
    });
    app.pc.fake.before(Call::StopService, |fake| {
        assert!(!fake.is_running("helper.exe"));
        Ok(())
    });
    // Another app uses a program with the same name as a part of the Xbox app.
    let web = |package: Option<&str>, parent| Running {
        parent,
        package: package.map(Into::into),
        ..Running::new("/windows/web.exe")
    };
    let xbox = app.pc.fake.programs().unwrap()[0].id;
    app.pc.fake.run(web(Some(XBOX_APP), xbox));
    let others = app.pc.fake.run(web(None, 0));
    assert_eq!(app.run(&switch(XBOX, &COYOTE)), "switched to Coyote");
    assert!(app.pc.fake.program_file(others).is_some());
}

/// The Xbox app can start Steam and Battle.net from its library.
#[test]
fn a_program_that_the_xbox_app_has_started_stays_open_without_a_question() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::with_open(&[XBOX_APP]);
        let xbox = app.pc.fake.programs().unwrap()[0].id;
        let steam = app.pc.fake.run(Running {
            parent: xbox,
            window: Some("Steam".into()),
            ..Running::new("/steam/steam.exe")
        });
        assert_eq!(app.run(&switch(launcher, &COYOTE)), "switched to Coyote");
        assert!(app.pc.fake.program_file(steam).is_some());
    }
}

/// Windows runs parts of many apps in programs of its own. Such a program has the package name of the
/// app, no parent in the package, and a name that other apps use as well.
fn helper(package: &str) -> Running {
    Running {
        package: Some(package.into()),
        ..Running::new("/windows/System32/RuntimeBroker.exe")
    }
}

/// On the owner's PC, one `RuntimeBroker.exe` of the closed Xbox app made every switch fail.
#[test]
fn a_helper_of_windows_is_closed_and_the_one_of_another_app_stays() {
    for (launcher, of) in [
        (XBOX, XBOX_APP),
        (MICROSOFT_STORE, XBOX_APP),
        (MICROSOFT_STORE, STORE_APP),
    ] {
        for open in OPEN {
            let case = format!("{launcher}, helper of {of}, open: {open:?}");
            let mut app = App::with_open(open);
            let left = app.pc.fake.run(helper(of));
            let others = app.pc.fake.run(helper("Example.Other_1234567890abc"));
            let begin = app.pc.fake.now();
            let ends = app.run(&switch(launcher, &COYOTE));
            assert_eq!(ends, "switched to Coyote", "{case}");
            assert_eq!(app.pc.fake.program_file(left), None, "{case}");
            assert!(app.pc.fake.program_file(others).is_some(), "{case}");
            assert!((app.pc.fake.now() - begin).whole_seconds() <= 5, "{case}");
            the_other_is_untouched(&app, launcher, &case);
            // A helper alone does not mean that the app was open.
            let other = app_of(other(launcher));
            let was_open = open.contains(&other);
            assert_eq!(app.pc.is_open(other), was_open, "{case}: as before");
        }
    }
}

#[test]
fn a_helper_of_windows_alone_is_not_an_open_app() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let package = app_of(launcher);
        // The app does not appear, and only its helper does.
        let mut app = App::new();
        app.pc
            .fake
            .on(Changed::PackageOpened(package.into()), move |fake| {
                fake.end(&format!("{}.exe", package.split('_').next().unwrap()));
                fake.run(helper(package));
            });
        let ends = app.run(&switch(launcher, &COYOTE));
        assert_eq!(ends, "DidNotStart, then Open");
        let at = usize::from(launcher == MICROSOFT_STORE);
        assert!(!app.launchers[at].is_open().unwrap());
        app.pc.fake.run(Running {
            package: Some(package.into()),
            ..Running::new("/apps/of_its_own.exe")
        });
        assert!(app.launchers[at].is_open().unwrap());
    }
}

/// Nobody knows whether such a helper writes the profile, so none may run while the app writes.
#[test]
fn a_helper_that_starts_in_between_stops_the_switch() {
    for (launcher, of) in [
        (XBOX, XBOX_APP),
        (MICROSOFT_STORE, XBOX_APP),
        (MICROSOFT_STORE, STORE_APP),
    ] {
        let mut app = App::with_open(&[XBOX_APP]);
        let mut started = false;
        app.pc.fake.before(Call::StopService, move |fake| {
            if !std::mem::replace(&mut started, true) {
                fake.run(helper(of));
            }
            Ok(())
        });
        let case = format!("{launcher}, helper of {of}");
        let ends = app.run(&switch(launcher, &COYOTE));
        assert_eq!(ends, "SwitchFailed", "{case}");
        assert_eq!(app.signed_in(launcher), "Grizzly", "{case}");
        the_other_is_untouched(&app, launcher, &case);
    }
}

#[test]
fn an_app_that_does_not_close_stops_the_switch_before_any_change() {
    for (launcher, stubborn) in [
        (XBOX, XBOX_APP),
        (MICROSOFT_STORE, XBOX_APP),
        (MICROSOFT_STORE, STORE_APP),
    ] {
        let mut app = App::new();
        app.pc.fake.run(Running {
            package: Some(stubborn.into()),
            closing: Closing::Never,
            ..Running::new("/apps/stubborn.exe")
        });
        app.pc
            .fake
            .before(Call::SetValue, |_| panic!("nothing may change"));
        let begin = app.pc.fake.now();
        let code = match (launcher, stubborn) {
            (MICROSOFT_STORE, XBOX_APP) => "XboxDidNotClose",
            _ => "DidNotClose",
        };
        assert_eq!(app.run(&switch(launcher, &COYOTE)), code);
        let line = format!("failed code={code:?} running=\"stubborn.exe\"");
        assert!(log(&app).contains(&line));
        let took = (app.pc.fake.now() - begin).whole_seconds();
        assert!((20..=26).contains(&took), "{took}");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        assert!(!app.pc.note());
    }
}

// The service

#[test]
fn a_service_that_windows_does_not_let_the_app_stop_needs_an_administrator() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for open in [&[][..], &[XBOX_APP, STORE_APP]] {
            let mut app = App::with_open(open);
            app.pc.fake.fail(Call::StopService, u32::MAX, ACCESS_DENIED);
            assert_eq!(app.run(&switch(launcher, &COYOTE)), "NeedsAdministrator");
            assert_eq!(app.signed_in(launcher), "Grizzly");
            the_other_is_untouched(&app, launcher, launcher);
            assert!(!app.pc.note());
            for of_open in open {
                assert!(
                    app.pc.is_open(of_open),
                    "{launcher}: {of_open} is open again"
                );
            }
        }
    }
}

/// Lets the service need this many seconds for a stop or a start.
fn service_takes(pc: &Pc, stops: u64, starts: u64) {
    for (changed, seconds, then) in [
        (
            Changed::ServiceStopped(SERVICE.into()),
            stops,
            ServiceState::Stopped,
        ),
        (
            Changed::ServiceStarted(SERVICE.into()),
            starts,
            ServiceState::Running,
        ),
    ] {
        pc.fake.on(changed, move |fake| {
            fake.set_service(SERVICE, ServiceState::Changing);
            fake.after(Duration::from_secs(seconds), move |fake| {
                fake.set_service(SERVICE, then);
            });
        });
    }
}

#[test]
fn a_slow_service_is_waited_for_but_not_forever() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for (stops, starts, ends, signed_in) in [
            (15, 15, "switched to Coyote", "Coyote"),
            (30, 0, "SwitchFailed", "Grizzly"),
        ] {
            let case = format!("{launcher}, {stops} s, {starts} s");
            let mut app = App::with_open(&[XBOX_APP]);
            service_takes(&app.pc, stops, starts);
            assert_eq!(app.run(&switch(launcher, &COYOTE)), ends, "{case}");
            assert_eq!(app.signed_in(launcher), signed_in, "{case}");
            the_other_is_untouched(&app, launcher, &case);
            assert!(!app.pc.note(), "{case}");
        }
    }
}

/// The time that the service was already busy counts too.
#[test]
fn the_service_gets_20_seconds_in_all() {
    let pc = Pc::new();
    pc.fake.set_service(SERVICE, ServiceState::Changing);
    pc.fake.after(Duration::from_secs(15), |fake| {
        fake.set_service(SERVICE, ServiceState::Running);
    });
    service_takes(&pc, 15, 0);
    let began = pc.fake.now();
    let stopped = gaming_services::stopped_during(&*pc.fake, || Ok(()));
    assert!(stopped.is_err());
    assert_eq!((pc.fake.now() - began).whole_seconds(), 20);
}

#[test]
fn a_service_that_does_not_start_again_is_named_and_can_be_started_later() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for later in [Task::PutBack, Task::LeaveIt] {
            let case = format!("{launcher}, {later:?}");
            let mut app = App::with_open(&[XBOX_APP]);
            let broken = Arc::new(Mutex::new(true));
            let is_broken = broken.clone();
            app.pc.fake.before(Call::StartService, move |_| {
                if *lock(&is_broken) {
                    return Err(refused(ODD));
                }
                Ok(())
            });
            let ends = app.run(&switch(launcher, &COYOTE));
            assert_eq!(ends, "ServiceDidNotStart, then PutBack", "{case}");
            assert_eq!(app.signed_in(launcher), "Grizzly", "{case}");
            assert_eq!(app.signed_in(other(launcher)), "Grizzly", "{case}");
            assert!(app.pc.note(), "{case}");

            *lock(&broken) = false;
            let mut app = App::start(app.pc.clone());
            let mut request = Request::new(later);
            request.answers.agree(Problem::Interrupted);
            app.run(&request);
            assert_eq!(app.signed_in(launcher), "Grizzly", "{case}");
            the_other_is_untouched(&app, launcher, &case);
            assert!(!app.pc.note(), "{case}");
        }
    }
}

fn refused(code: i32) -> Error {
    Error::System {
        tried: "made-up error".into(),
        source: std::io::Error::from_raw_os_error(code),
    }
}

/// Another program starts the service while the app writes. Then the service has read half of it.
#[test]
fn a_service_that_starts_in_between_does_not_keep_old_values() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::with_open(&[XBOX_APP]);
        let pc = Arc::downgrade(&app.pc);
        let mut times = 0;
        app.pc.fake.before(Call::SetValue, move |fake| {
            let by_app = !pc.upgrade().unwrap().not_the_app.load(Ordering::SeqCst);
            times += u32::from(by_app);
            if by_app && times == 1 {
                fake.set_service(SERVICE, ServiceState::Running);
            }
            Ok(())
        });
        assert_eq!(app.run(&switch(launcher, &COYOTE)), "SwitchFailed");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

#[test]
fn an_xbox_app_that_the_user_opens_during_a_store_switch_stays_signed_in() {
    let mut app = App::with_open(&[XBOX_APP]);
    let pc = Arc::downgrade(&app.pc);
    let mut opened = false;
    // Both apps are closed at this moment, and the service still runs.
    app.pc.fake.before(Call::StopService, move |_| {
        if !std::mem::replace(&mut opened, true) {
            pc.upgrade().unwrap().open(XBOX_APP);
        }
        Ok(())
    });
    assert_eq!(app.run(&switch(MICROSOFT_STORE, &COYOTE)), "SwitchFailed");
    assert_eq!(app.signed_in(MICROSOFT_STORE), "Grizzly");
    assert!(app.pc.is_open(XBOX_APP));
    the_other_is_untouched(&app, MICROSOFT_STORE, "opened in between");
}

#[test]
fn an_xbox_app_that_opens_right_after_the_change_gets_its_profile_back() {
    let mut app = App::with_open(&[XBOX_APP]);
    let pc = Arc::downgrade(&app.pc);
    let opened = AtomicBool::new(false);
    let changed = Changed::Value("PrimaryWebAccountId".into());
    app.pc.fake.on(changed, move |_| {
        if !opened.swap(true, Ordering::SeqCst) {
            pc.upgrade().unwrap().open(XBOX_APP);
        }
    });
    assert_eq!(app.run(&switch(MICROSOFT_STORE, &COYOTE)), "SwitchFailed");
    assert_eq!(app.signed_in(MICROSOFT_STORE), "Grizzly");
    assert!(app.pc.is_open(XBOX_APP));
    the_other_is_untouched(&app, MICROSOFT_STORE, "opened right after");
}

// Every call fails, crashes and is cut off once

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    Fails,
    Denied,
    Crashes,
    /// The app is ended here. The job goes on, and the test looks at a copy of the PC.
    Ends,
}

/// The PC as it was when the app was ended.
type Copied = Arc<Mutex<Option<Arc<Pc>>>>;

/// Something happens at the change with this number, counted from 1. Returns how many changes there
/// were, and the copy of the PC.
fn plan(pc: &Arc<Pc>, number: u32, how: How) -> (Arc<AtomicU32>, Copied) {
    let count = Arc::new(AtomicU32::new(0));
    let copy = Arc::new(Mutex::new(None));
    for call in CHANGES {
        let (count, copy, weak) = (count.clone(), copy.clone(), Arc::downgrade(pc));
        pc.fake.before(call, move |_| {
            let pc = weak.upgrade().unwrap();
            if pc.not_the_app.load(Ordering::SeqCst)
                || count.fetch_add(1, Ordering::SeqCst) + 1 != number
            {
                return Ok(());
            }
            match how {
                How::Fails => Err(refused(ODD)),
                How::Denied => Err(refused(ACCESS_DENIED)),
                How::Crashes => std::panic::resume_unwind(Box::new("a crash on purpose")),
                How::Ends => {
                    *lock(&copy) = Some(pc.copied());
                    Ok(())
                }
            }
        });
    }
    (count, copy)
}

/// Runs the job once for each change in it. `check` gets the app after the job, its last words and
/// the copy.
fn at_every_change(
    start: impl Fn() -> App,
    request: &Request,
    how: How,
    check: impl Fn(App, &str, Option<Arc<Pc>>, &str),
) {
    for number in 1.. {
        let mut app = start();
        let (count, copy) = plan(&app.pc, number, how);
        let ends = app.run(request);
        if count.load(Ordering::SeqCst) < number {
            assert!(number > 3, "the job has changed nothing");
            return;
        }
        let copy = lock(&copy).take();
        let case = format!("{request:?}, {how:?} at {number}, {ends}");
        check(app, &ends, copy, &case);
    }
}

const OPEN: [&[&str]; 3] = [&[], &[XBOX_APP], &[XBOX_APP, STORE_APP]];

#[test]
fn a_failure_at_any_change_of_a_switch_leaves_one_of_the_two_accounts() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for open in OPEN {
            for how in [How::Fails, How::Denied, How::Crashes] {
                let request = switch(launcher, &COYOTE);
                at_every_change(
                    || App::with_open(open),
                    &request,
                    how,
                    |app, ends, _, case| {
                        let case = format!("{case}, open: {open:?}");
                        let done = ends.starts_with("switched") || ends.ends_with("then Open");
                        let user = if done { "Coyote" } else { "Grizzly" };
                        assert_eq!(app.signed_in(launcher), user, "{case}");
                        the_other_is_untouched(&app, launcher, &case);
                        assert!(!app.pc.note(), "{case}");
                        if open.contains(&XBOX_APP) && launcher == MICROSOFT_STORE {
                            assert!(app.pc.is_open(XBOX_APP), "{case}: open again");
                        }
                    },
                );
            }
        }
    }
}

type UserAct = fn(&Pc);

/// What the user does after the app was ended, and before it starts again.
const IN_BETWEEN: [(&str, UserAct); 6] = [
    ("nothing", |_| {}),
    ("opens the Xbox app", |pc| pc.open(XBOX_APP)),
    ("opens the Store", |pc| pc.open(STORE_APP)),
    ("opens and closes the Xbox app", |pc| {
        pc.open(XBOX_APP);
        pc.close(XBOX_APP);
    }),
    ("leaves a helper of the Xbox app", |pc| {
        pc.close(XBOX_APP);
        pc.fake.run(helper(XBOX_APP));
    }),
    ("restarts the PC", |pc| {
        pc.close(XBOX_APP);
        pc.close(STORE_APP);
        pc.by_itself(|| {
            use raswitcher_core::os::Services;
            pc.fake.start_service(SERVICE).unwrap();
        });
    }),
];

/// Starts the app again after it was ended, and looks whether everything is in order.
fn repairs(cut_off: &Arc<Pc>, launcher: &str, wanted: &[&str], case: &str) {
    for (what, act) in IN_BETWEEN {
        for answer in [Task::PutBack, Task::LeaveIt] {
            let case = format!("{case}, the user {what}, {answer:?}");
            let pc = cut_off.copied();
            act(&pc);
            let mut app = App::start(pc);
            let mut ends = app.run(&Request::new(answer.clone()));
            if ends.starts_with("Interrupted") {
                ends = app.put_back();
            }
            let case = format!("{case}, {ends}");
            assert!(!app.pc.note(), "{case}");
            the_other_is_untouched(&app, launcher, &case);
            let user = app.signed_in(launcher);
            if answer == Task::PutBack {
                assert!(wanted.contains(&&*user), "{case}: {user}");
                assert!(!ends.starts_with("put back") || user == "Grizzly", "{case}");
            }
            // The next switch works as if nothing had happened.
            if user != "nobody" && user != "half" {
                assert_eq!(
                    app.run(&switch(launcher, &COYOTE)),
                    "switched to Coyote",
                    "{case}"
                );
                the_other_is_untouched(&app, launcher, &case);
            }
        }
    }
}

#[test]
fn the_next_start_repairs_an_xbox_switch_that_was_cut_off() {
    a_switch_is_cut_off(XBOX);
}

#[test]
fn the_next_start_repairs_a_store_switch_that_was_cut_off() {
    a_switch_is_cut_off(MICROSOFT_STORE);
}

fn a_switch_is_cut_off(launcher: &str) {
    let request = switch(launcher, &COYOTE);
    for open in [OPEN[0], OPEN[2]] {
        at_every_change(
            || App::with_open(open),
            &request,
            How::Ends,
            |app, ends, copy, case| {
                assert_eq!(ends, "switched to Coyote", "{case}");
                the_other_is_untouched(&app, launcher, case);
                repairs(&copy.unwrap(), launcher, &["Grizzly", "Coyote"], case);
            },
        );
    }
}

/// The way back is cut off too. It begins after the service could not be started once.
#[test]
fn the_next_start_repairs_a_way_back_that_was_cut_off() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let start = || {
            let app = App::with_open(&[XBOX_APP]);
            app.pc.fake.fail(Call::StartService, 1, ODD);
            app
        };
        let request = switch(launcher, &COYOTE);
        at_every_change(start, &request, How::Ends, |app, ends, copy, case| {
            assert_eq!(ends, "SwitchFailed", "{case}");
            assert_eq!(app.signed_in(launcher), "Grizzly", "{case}");
            repairs(&copy.unwrap(), launcher, &["Grizzly"], case);
        });
    }
}

// Adding an account by hand

type Act = fn(&Arc<Pc>, &str);

/// What the user does after 3 seconds, how the job ends, and who is signed in then.
const SIGN_INS: [(&str, Option<&User>, Act, &str, &str); 6] = [
    (
        "a new account",
        None,
        |pc, l| user_signs_in(pc, l, &JELLYFISH),
        "signed in Jellyfish",
        "Jellyfish",
    ),
    (
        "a saved account",
        None,
        |pc, l| user_signs_in(pc, l, &COYOTE),
        "signed in Coyote, was saved",
        "Coyote",
    ),
    (
        "the wanted account",
        Some(&COYOTE),
        |pc, l| user_signs_in(pc, l, &COYOTE),
        "signed in Coyote, was saved",
        "Coyote",
    ),
    (
        "another account",
        Some(&COYOTE),
        |pc, l| user_signs_in(pc, l, &JELLYFISH),
        "signed in Jellyfish, instead of Coyote",
        "Jellyfish",
    ),
    (
        "signed out, then the same account",
        None,
        |pc, l| {
            user_signs_out(pc, l);
            let launcher = l.to_owned();
            pc.after(3, move |pc| user_signs_in(pc, &launcher, &GRIZZLY));
        },
        "signed in Grizzly, was saved",
        "Grizzly",
    ),
    (
        "cancel",
        None,
        |pc, _| pc.cancel.store(true, Ordering::SeqCst),
        "Cancelled",
        "Grizzly",
    ),
];

fn user_signs_out(pc: &Pc, launcher: &str) {
    if launcher == XBOX {
        pc.xbox_signs_out();
    } else {
        pc.store_signs_out();
    }
}

#[test]
fn every_result_of_a_sign_in_by_hand() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for open in OPEN {
            for (what, asked_for, act, ends, signed_in) in SIGN_INS {
                let case = format!("{launcher}, {what}, open: {open:?}");
                let mut app = App::with_open(open);
                app.pc.after(3, move |pc| act(pc, launcher));
                let request = asked_for.map_or(add(launcher), |user| sign_in_to(launcher, user));
                let name = |words: String| words.replace("jellyfish@example.com", "Jellyfish");
                assert_eq!(name(app.run(&request)), ends, "{case}");
                assert_eq!(app.signed_in(launcher), signed_in, "{case}");
                the_other_is_untouched(&app, launcher, &case);
                assert!(!app.pc.note(), "{case}");
                if launcher == MICROSOFT_STORE {
                    let was_open = open.contains(&XBOX_APP);
                    assert_eq!(app.pc.is_open(XBOX_APP), was_open, "{case}: as before");
                }
                assert_eq!(
                    app.run(&switch(launcher, &COYOTE)),
                    "switched to Coyote",
                    "{case}"
                );
                the_other_is_untouched(&app, launcher, &case);
            }
        }
    }
}

fn sign_in_to(launcher: &str, user: &User) -> Request {
    sign_in(launcher, user)
}

/// The user signs out, and then thinks better of it.
#[test]
fn cancel_after_signing_out_puts_the_account_back() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::with_open(&[XBOX_APP]);
        app.pc.after(3, move |pc| user_signs_out(pc, launcher));
        app.pc
            .after(6, |pc| pc.cancel.store(true, Ordering::SeqCst));
        assert_eq!(app.run(&add(launcher)), "Cancelled");
        assert_eq!(app.signed_in(launcher), "Grizzly");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

#[test]
fn a_failure_at_any_change_of_a_sign_in_leaves_a_whole_account() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        for how in [How::Fails, How::Denied, How::Crashes] {
            at_every_change_of_a_sign_in(launcher, how, |app, ends, _, case| {
                let user = app.signed_in(launcher);
                let done = ends.starts_with("signed in") || ends.ends_with("then Open");
                assert_eq!(user, if done { "Jellyfish" } else { "Grizzly" }, "{case}");
                the_other_is_untouched(&app, launcher, case);
                assert!(!app.pc.note(), "{case}");
            });
        }
    }
}

#[test]
fn the_next_start_repairs_a_sign_in_that_was_cut_off() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        at_every_change_of_a_sign_in(launcher, How::Ends, |_, _, copy, case| {
            repairs(&copy.unwrap(), launcher, &["Grizzly", "Jellyfish"], case);
        });
    }
}

/// The Store then names the earlier account, but the Xbox app has lost its profile.
#[test]
fn a_failure_after_a_new_sign_in_to_the_same_account_keeps_the_other() {
    let start = || {
        let app = App::with_open(&[XBOX_APP]);
        app.pc.after(3, |pc| pc.store_signs_out());
        app.pc.after(6, |pc| pc.store_signs_in(&GRIZZLY));
        app
    };
    let request = sign_in(MICROSOFT_STORE, &GRIZZLY);
    for how in [How::Fails, How::Denied, How::Crashes] {
        at_every_change(start, &request, how, |app, _, _, case| {
            assert_eq!(app.signed_in(MICROSOFT_STORE), "Grizzly", "{case}");
            the_other_is_untouched(&app, MICROSOFT_STORE, case);
            assert!(!app.pc.note(), "{case}");
        });
    }
    at_every_change(start, &request, How::Ends, |_, _, copy, case| {
        repairs(&copy.unwrap(), MICROSOFT_STORE, &["Grizzly"], case);
    });
}

/// The service does not stop at all, also not when the app repairs the last job.
#[test]
fn a_repair_without_the_right_to_stop_the_service_keeps_the_profile() {
    for answer in [Task::PutBack, Task::LeaveIt] {
        let app = App::with_open(&[XBOX_APP]);
        let (_, copy) = plan(&app.pc, 2, How::Ends);
        app.pc.after(3, |pc| pc.store_signs_in(&JELLYFISH));
        let mut app = app;
        app.run(&add(MICROSOFT_STORE));
        let cut_off = lock(&copy).take().unwrap();
        cut_off.by_itself(|| cut_off.store_signs_in(&GRIZZLY));
        assert_eq!(cut_off.xbox(), "nobody");
        let mut app = App::start(cut_off);
        app.pc
            .fake
            .before(Call::StopService, |_| Err(refused(ACCESS_DENIED)));
        let ends = app.run(&Request::new(answer.clone()));
        assert_eq!(app.pc.xbox(), "Grizzly", "{answer:?}, {ends}");
        assert!(!app.pc.note(), "{answer:?}, {ends}");
        assert!(app.pc.service_runs(), "{answer:?}, {ends}");
    }
}

/// In the Xbox app a Cancel follows the sign-out.
fn at_every_change_of_a_sign_in(
    launcher: &'static str,
    how: How,
    check: impl Fn(App, &str, Option<Arc<Pc>>, &str),
) {
    let start = || {
        let app = App::with_open(&[XBOX_APP]);
        if launcher == XBOX {
            app.pc
                .after(6, |pc| pc.cancel.store(true, Ordering::SeqCst));
        } else {
            app.pc.after(3, |pc| pc.store_signs_in(&JELLYFISH));
        }
        app
    };
    at_every_change(start, &add(launcher), how, check);
}

/// Then the service cannot restart, and the user can go on playing.
#[test]
fn a_sign_in_to_the_store_does_not_disturb_a_game() {
    let mut app = App::new();
    app.pc.after(2, |pc| {
        pc.fake
            .run(Running::new("/games/XboxGames/Example/Content/game.exe"));
    });
    app.pc.after(3, |pc| pc.store_signs_in(&JELLYFISH));
    app.pc
        .fake
        .before(Call::StopService, |_| panic!("the game needs it"));
    assert_eq!(
        app.run(&add(MICROSOFT_STORE)),
        "signed in jellyfish@example.com"
    );
    assert_eq!(app.pc.store(), "Jellyfish");
    assert_eq!(app.pc.xbox(), "Grizzly", "for the next start");
}

// Confirming

#[test]
fn a_login_that_the_xbox_app_refuses_leads_to_a_new_sign_in() {
    let mut app = App::new();
    app.pc.refuse(&COYOTE);
    app.pc.after(10, |pc| pc.xbox_signs_in(&COYOTE));
    assert_eq!(
        app.run(&switch(XBOX, &COYOTE)),
        "signed in Coyote, was saved"
    );
    the_other_is_untouched(&app, XBOX, "signs in again");

    let mut app = App::with_open(&[XBOX_APP]);
    app.pc.refuse(&COYOTE);
    app.pc
        .after(10, |pc| pc.cancel.store(true, Ordering::SeqCst));
    assert_eq!(app.run(&switch(XBOX, &COYOTE)), "Cancelled");
    assert_eq!(app.pc.xbox(), "Grizzly");
    the_other_is_untouched(&app, XBOX, "cancels");
}

#[test]
fn an_account_that_does_not_show_in_time_is_not_confirmed() {
    // Windows still names the account from before.
    let mut app = App::new();
    let live = key(pc::XBOX_LIVE);
    app.pc
        .fake
        .on(Changed::PackageOpened(XBOX_APP.into()), move |fake| {
            fake.set_value(&live, "Xuid", &Value::Text("1001".into()))
                .unwrap();
        });
    let begin = app.pc.fake.now();
    assert_eq!(
        app.run(&switch(XBOX, &COYOTE)),
        "switched to Coyote, not confirmed"
    );
    assert!((30..=35).contains(&(app.pc.fake.now() - begin).whole_seconds()));
    let accounts = app.jobs.accounts.read().unwrap();
    assert_eq!(accounts.find(XBOX, "1002").unwrap().uses, 0);

    // The Store takes its earlier account again.
    let mut app = App::new();
    app.pc.xbox_signs_out();
    let pc = Arc::downgrade(&app.pc);
    app.pc
        .fake
        .on(Changed::PackageOpened(STORE_APP.into()), move |_| {
            pc.upgrade()
                .unwrap()
                .after(1, |pc| pc.store_signs_in(&GRIZZLY));
        });
    let begin = app.pc.fake.now();
    let ends = app.run(&switch(MICROSOFT_STORE, &COYOTE));
    assert_eq!(ends, "switched to Coyote, not confirmed");
    assert!((15..=20).contains(&(app.pc.fake.now() - begin).whole_seconds()));
}

#[test]
fn an_app_that_does_not_appear_did_not_start() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::new();
        let pc = Arc::downgrade(&app.pc);
        app.pc
            .fake
            .on(Changed::PackageOpened(app_of(launcher).into()), move |_| {
                pc.upgrade().unwrap().close(app_of(launcher));
            });
        let ends = app.run(&switch(launcher, &COYOTE));
        assert_eq!(ends, "DidNotStart, then Open");
        assert_eq!(app.signed_in(launcher), "Coyote");
        the_other_is_untouched(&app, launcher, launcher);
    }
}

/// The display follows what the user does. In the Xbox app, the app signs out itself.
#[test]
fn a_sign_in_shows_each_step() {
    use raswitcher_core::launcher::Step::*;
    let mut app = App::new();
    app.pc.after(3, |pc| {
        assert_eq!(pc.xbox(), "nobody");
        pc.xbox_signs_in(&JELLYFISH);
        pc.set(&key(pc::XBOX_LIVE), "Gamertag", Value::Text(String::new()));
        pc.after(2, |pc| pc.xbox_signs_in(&JELLYFISH));
    });
    app.run(&add(XBOX));
    let expected = [
        Checking,
        Closing,
        Saving,
        Writing,
        Starting,
        WaitingForSignIn,
        FinishingSignIn,
    ];
    assert_eq!(*lock(&app.pc.steps), expected);

    let mut app = App::new();
    app.pc.after(3, |pc| pc.store_signs_out());
    app.pc.after(6, |pc| pc.store_signs_in(&JELLYFISH));
    app.run(&add(MICROSOFT_STORE));
    let expected = [WaitingForSignOut, WaitingForSignIn, FinishingSignIn];
    assert_eq!(lock(&app.pc.steps)[3..], expected);

    // Nobody has to sign out first.
    let mut app = App::new();
    app.pc.store_signs_out();
    app.pc.after(3, |pc| pc.store_signs_in(&JELLYFISH));
    app.run(&add(MICROSOFT_STORE));
    assert!(lock(&app.pc.steps).contains(&WaitingForSignIn));
}

/// After the sign-out, `XboxLive` still names the old account. It is not taken for a new sign-in.
#[test]
fn the_old_account_is_not_the_new_sign_in() {
    let mut app = App::with_open(&[XBOX_APP]);
    app.pc.after(60, |pc| {
        let live = pc.fake.value(&key(pc::XBOX_LIVE), "Gamertag").unwrap();
        assert_eq!(live, Some(Value::Text("Grizzly".into())));
        pc.xbox_signs_in(&GRIZZLY);
    });
    assert_eq!(app.run(&add(XBOX)), "signed in Grizzly, was saved");
    the_other_is_untouched(&app, XBOX, "the same account");
}

/// The same for a switch: Windows refuses the login while `XboxLive` names the account already.
#[test]
fn an_old_name_does_not_confirm_a_switch() {
    let mut app = App::new();
    app.pc.by_itself(|| {
        for name in ["Xuid", "AccountIdV1"] {
            app.pc.fake.delete_value(&key(GAMING_AUTH), name).unwrap();
        }
    });
    let pc = Arc::downgrade(&app.pc);
    let refused = AtomicBool::new(false);
    let opened = Changed::PackageOpened(XBOX_APP.into());
    app.pc.fake.on(opened, move |_| {
        if !refused.swap(true, Ordering::SeqCst) {
            pc.upgrade().unwrap().after(3, |pc| pc.xbox_signs_out());
        }
    });
    app.pc.after(30, |pc| pc.xbox_signs_in(&GRIZZLY));
    assert_eq!(
        app.run(&switch(XBOX, &GRIZZLY)),
        "signed in Grizzly, was saved"
    );
}

/// Nobody has used the Xbox app since, so the app brings the profile back without a question.
#[test]
fn a_restart_after_the_sign_out_brings_the_profile_back() {
    let mut app = App::with_open(&[XBOX_APP]);
    // Close, the service stops, two deletes: then the service has not started yet.
    for number in [3, 4, 5] {
        let (_, copy) = plan(&app.pc, number, How::Ends);
        app.pc
            .after(9, |pc| pc.cancel.store(true, Ordering::SeqCst));
        assert_eq!(app.run(&add(XBOX)), "Cancelled");
        assert_eq!(app.pc.xbox(), "Grizzly");
        let cut_off = lock(&copy).take().unwrap();
        let signed_out = ["Grizzly", "half", "nobody"][number as usize - 3];
        assert_eq!(cut_off.xbox(), signed_out);
        cut_off.fake.set_service(SERVICE, ServiceState::Running);
        let mut after = App::start(cut_off);
        assert_eq!(after.run(&Request::new(Task::PutBack)), "put back Grizzly");
        assert_eq!(after.pc.xbox_after_opening(), "Grizzly");
        the_other_is_untouched(&after, XBOX, "restarted");
        app = App::with_open(&[XBOX_APP]);
    }
}

/// The gamertag comes a moment after the ID. The account waits a little for it, and not for long.
#[test]
fn a_new_xbox_account_waits_for_its_name() {
    for (named_after, name) in [(Some(3), "Jellyfish"), (Some(9), "jellyfish@example.com")] {
        let mut app = App::with_open(&[XBOX_APP]);
        let live = key(pc::XBOX_LIVE);
        app.pc.after(3, move |pc| {
            pc.xbox_signs_in(&JELLYFISH);
            pc.set(&live, "Xuid", Value::Text("1001".into()));
            if let Some(seconds) = named_after {
                let live = live.clone();
                pc.after(seconds, move |pc| {
                    pc.set(&live, "Xuid", Value::Text("1003".into()));
                });
            }
        });
        let begin = app.pc.fake.now();
        assert_eq!(app.run(&add(XBOX)), format!("signed in {name}"));
        assert!((app.pc.fake.now() - begin).whole_seconds() <= 9);
        // A later look shows the name, and the next switch saves it.
        app.pc.fake.pass(Duration::from_secs(9));
        let rows = app.jobs.list(&*app.launchers[0]).unwrap();
        assert_eq!(rows[0].account.name, "Jellyfish");
        assert_eq!(app.run(&switch(XBOX, &GRIZZLY)), "switched to Grizzly");
        let accounts = app.jobs.accounts.read().unwrap();
        assert_eq!(accounts.find(XBOX, "1003").unwrap().name, "Jellyfish");
    }
}

#[test]
fn half_of_a_profile_is_nobody_and_does_not_stay() {
    let mut app = App::new();
    app.pc.xbox_signs_out();
    app.pc.set(
        &key(GAMING_AUTH),
        "AccountIdV1",
        Value::Text(COYOTE.puid.into()),
    );
    assert_eq!(app.launchers[0].signed_in().unwrap(), SignedIn::Nobody);
    app.launchers[0].finish(true).unwrap();
    assert_eq!(app.pc.xbox(), "nobody");
    assert_eq!(app.run(&switch(XBOX, &COYOTE)), "switched to Coyote");
    assert_eq!(app.pc.store(), "Grizzly");
}

#[test]
fn a_removed_account_is_only_taken_off_the_list() {
    for launcher in [XBOX, MICROSOFT_STORE] {
        let mut app = App::new();
        let before = app.pc.fake.registry();
        let request = Request::new(Task::Remove {
            launcher: launcher.into(),
            account: id(launcher, &COYOTE),
        });
        assert_eq!(app.run(&request), "nothing");
        assert_eq!(app.pc.fake.registry(), before);
        assert_eq!(app.jobs.accounts.read().unwrap().of(launcher).len(), 1);
    }
}

fn log(app: &App) -> String {
    std::fs::read_to_string(app.pc.app_folder().join("Logs/raswitcher.log")).unwrap()
}

#[test]
fn the_log_names_no_account() {
    let mut app = App::with_open(&[XBOX_APP]);
    app.pc.fake.fail(Call::StartService, 1, ODD);
    for launcher in [XBOX, MICROSOFT_STORE] {
        app.run(&switch(launcher, &COYOTE));
        app.run(&switch(launcher, &COYOTE));
    }
    let log = log(&app);
    assert!(log.contains("SwitchFailed"));
    for user in pc::USERS {
        for private in [user.name, user.puid, &user.xuid.to_string(), "example.com"] {
            assert!(!log.contains(private), "{private}");
        }
    }
}

/// `installer/test.Tests.ps1` reads the same file, so the script of the final tests cannot expect
/// other lines than the app writes.
#[test]
fn the_script_of_the_final_tests_reads_these_lines() {
    let mut app = App::with_open(&[XBOX_APP]);
    for launcher in [XBOX, MICROSOFT_STORE] {
        app.pc
            .after(3, move |pc| user_signs_in(pc, launcher, &JELLYFISH));
        app.run(&add(launcher));
        for user in [&COYOTE, &GRIZZLY] {
            let done = format!("switched to {}", user.name);
            assert_eq!(app.run(&switch(launcher, user)), done);
        }
    }
    app.pc.fake.fail(Call::StartService, 1, ODD);
    assert_eq!(app.run(&switch(XBOX, &COYOTE)), "SwitchFailed");
    let sample = include_str!("../../../installer/test-logs/microsoft.log");
    log_sample::compare(&app.pc.app_folder(), "microsoft.log", sample);
}
