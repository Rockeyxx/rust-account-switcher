//! The real backend with a made-up launcher: every job, every button of a problem, an interrupted
//! job at the start, and leaving the app during each step.

mod shared;
#[path = "shared/web_pictures.rs"]
mod web_pictures;

use std::{
    cell::Cell,
    fs,
    sync::{Arc, mpsc},
    time::Duration,
};

use raswitcher::{
    desk::{Asking, Desk, Mode},
    os::autostart,
    pictures::Picture,
    real::Real,
    ui::Page,
    views::{Launcher, OnClose, Settings},
    worker::{Address, Backend, Report, Task, Wish},
};
use raswitcher_core::{
    error::Problem,
    launcher::Step,
    os::{System, fake::Call},
    settings::WindowPlace,
};
use shared::{
    PLAIN,
    made_up::{
        self, KEY, PROGRAM, Scene, Style, World, end_app, fail, open_for_other_user, stop_with,
    },
    real,
};
use web_pictures::{png, save_with_picture};

const ACCESS_DENIED: i32 = if cfg!(windows) { 5 } else { 13 };

const STEAM: Style = Style {
    like_steam: true,
    ..PLAIN
};

/// The app after a start, without a window.
struct App {
    world: World,
    real: Arc<Real>,
    desk: Desk,
    reports: mpsc::Receiver<Report>,
}

impl App {
    fn start(world: World) -> Self {
        let real = Arc::new(real(&world.scene));
        let (sender, reports) = mpsc::channel();
        let mut desk = Desk::new(real.clone(), sender, || {});
        desk.begin();
        Self {
            world,
            real,
            desk,
            reports,
        }
    }

    /// Grizzly is signed in, Coyote is saved, and the launcher is open.
    fn with_two_accounts(style: Style) -> Self {
        let world = World::new(style);
        world.scene.open_launcher();
        world.scene.sign_in("coyote");
        let mut app = Self::start(world);
        app.add("grizzly");
        app.desk.cancel_edit();
        assert_eq!(app.state(), "grizzly");
        app
    }

    fn scene(&self) -> &Arc<Scene> {
        &self.world.scene
    }

    /// Who is signed in, as the launcher itself sees it.
    fn state(&self) -> String {
        self.scene().state()
    }

    fn launcher(&self) -> &Launcher {
        self.desk.launcher().unwrap()
    }

    fn names(&self) -> Vec<&str> {
        let accounts = self.launcher().accounts.iter();
        accounts.map(|account| account.shown_name()).collect()
    }

    fn note(&self) -> &str {
        self.desk.note.as_deref().unwrap_or_default()
    }

    /// Takes one report. While the job waits, the user signs in and says so.
    fn next(&mut self) {
        let report = self.reports.recv_timeout(Duration::from_secs(20));
        self.desk.report(report.expect("the job goes on"));
        let waits =
            matches!(&self.desk.mode, Mode::Working(working) if working.waits_for_sign_in());
        if waits {
            self.desk.wish(Wish::SignedIn);
        }
    }

    fn finish(&mut self) {
        while self.desk.working() {
            self.next();
        }
    }

    /// The user signs in to this account as soon as the launcher asks for it.
    fn will_sign_in(&self, user: &'static str) {
        self.scene().plan("wait", move |scene| {
            scene.pc.pass(Duration::from_secs(1));
            scene.sign_in(user);
            Ok(())
        });
        made_up::lock(&self.scene().moments).clear();
    }

    fn add(&mut self, user: &'static str) {
        self.will_sign_in(user);
        self.desk.add();
        self.finish();
        assert_eq!(self.state(), user, "{}", self.asked());
    }

    fn switch(&mut self, id: &str) {
        made_up::lock(&self.scene().moments).clear();
        self.desk.switch(id);
        self.finish();
    }

    /// The problem on the display, with the job behind its right button.
    fn asked(&self) -> String {
        match &self.desk.mode {
            Mode::Asking(asking) => match &**asking {
                Asking::Stopped(trouble) => {
                    let again = &trouble.again.task;
                    format!("{}, then {again:?}", trouble.problem.code())
                }
                _ => "another question".into(),
            },
            Mode::Idle => "nothing".into(),
            _ => "a job or the editor".into(),
        }
    }

    fn previous(&self) -> Option<&str> {
        match &self.desk.mode {
            Mode::Asking(asking) => match &**asking {
                Asking::Stopped(trouble) => trouble.previous.as_deref(),
                _ => None,
            },
            _ => None,
        }
    }

    fn yes(&mut self) {
        made_up::lock(&self.scene().moments).clear();
        self.desk.yes();
        self.finish();
    }

    fn no(&mut self) {
        self.desk.no();
        self.finish();
    }

    fn has_note(&self) -> bool {
        self.scene().app().join("switch.json").exists()
    }

    fn lost_logins_of_a_new_start(&self) -> Vec<String> {
        App::start(self.scene().copied()).lost_logins()
    }

    /// Switches to each account once and says whose login does not work any more.
    fn lost_logins(&mut self) -> Vec<String> {
        let ids: Vec<_> = self
            .launcher()
            .accounts
            .iter()
            .map(|a| a.id.clone())
            .collect();
        let mut lost = vec![];
        for id in ids {
            self.switch(&id);
            if self.state() != id {
                lost.push(id);
            }
        }
        lost
    }
}

#[test]
fn the_first_start_shows_the_launcher_and_who_is_signed_in() {
    let world = World::new(PLAIN);
    world.scene.sign_in("coyote");
    let app = App::start(world);
    let launcher = app.launcher();
    assert_eq!((&*launcher.id, &*launcher.name), (KEY, "Riot Games"));
    assert_eq!(launcher.signed_in.as_deref(), Some("coyote"));
    assert_eq!(app.names(), ["Name of coyote"]);
    // Looking changes nothing in the app's list.
    assert!(!app.scene().app().join("accounts.json").exists());
    let settings = app.real.content().settings.unwrap();
    assert_eq!(settings, Settings::default());
}

#[test]
fn accounts_are_added_switched_and_removed() {
    let mut app = App::with_two_accounts(PLAIN);
    assert_eq!(app.names(), ["Name of grizzly", "Name of coyote"]);

    app.switch("coyote");
    assert_eq!(app.state(), "coyote");
    assert_eq!(app.launcher().signed_in.as_deref(), Some("coyote"));
    assert_eq!(app.desk.picked.as_deref(), Some("grizzly"));
    assert!(
        app.note()
            .starts_with("Riot Games switched to this account in ")
    );
    assert_eq!(app.launcher().switches, 1);

    app.add("tiger");
    assert!(matches!(&app.desk.mode, Mode::Editing(draft) if draft.fresh));
    app.desk.type_label("Work");
    app.desk.save();
    assert_eq!(app.names(), ["Work", "Name of coyote", "Name of grizzly"]);

    app.desk.edit("grizzly");
    app.desk.ask_to_remove();
    app.yes();
    assert_eq!(app.note(), "Name of grizzly was removed.");
    assert_eq!(app.names(), ["Work", "Name of coyote"]);
    assert_eq!(app.lost_logins(), [""; 0]);

    // The next start reads the same from the disk.
    let next = App::start(app.scene().copied());
    assert_eq!(next.names().len(), 2);
    assert!(next.names().contains(&"Work"));
}

#[test]
fn a_sign_in_to_a_saved_or_to_another_account_says_so() {
    let mut app = App::with_two_accounts(PLAIN);
    app.add("coyote");
    assert_eq!(app.asked(), "nothing");
    assert_eq!(
        app.note(),
        "Signed in to Riot Games. The new login is saved."
    );

    let vault = app.scene().app().join("Vault");
    fs::remove_dir_all(vault).unwrap();
    app.switch("grizzly");
    assert_eq!(
        app.asked(),
        r#"LoginUnusable, then Switch("grizzly", None)"#
    );
    app.will_sign_in("tiger");
    app.desk.yes();
    app.finish();
    app.desk.cancel_edit();
    assert_eq!(
        app.note(),
        "You signed in to Name of tiger, not to Name of grizzly. Name of grizzly still needs a sign-in."
    );

    let mut app = App::with_two_accounts(Style {
        not_remembered: true,
        ..STEAM
    });
    app.add("coyote");
    let note = "Without “Remember me” this login lasts only 30 days.";
    assert!(app.note().ends_with(note), "{}", app.note());
}

#[test]
fn cancel_brings_the_earlier_account_back() {
    let mut app = App::with_two_accounts(PLAIN);
    app.desk.add();
    while !matches!(&app.desk.mode, Mode::Working(w) if w.waits()) {
        let report = app.reports.recv_timeout(Duration::from_secs(20));
        app.desk.report(report.unwrap());
    }
    app.desk.wish(Wish::Cancel);
    app.finish();
    assert_eq!(app.note(), "No account was added.");
    assert_eq!(app.state(), "grizzly");
    assert_eq!(app.lost_logins(), [""; 0]);
}

#[test]
fn a_label_and_a_picture_stay_also_for_an_account_that_was_never_switched() {
    let world = World::new(PLAIN);
    world.scene.sign_in("coyote");
    let mut app = App::start(world);
    let address = Address {
        launcher: KEY.into(),
        account: "coyote".into(),
    };
    let picture = Picture::from_file(&png([0, 0, 255, 255])).unwrap();
    let relabel = |label: Option<&str>, picture| {
        let label = label.map(Into::into);
        app.real.relabel(&address, label, picture).unwrap();
    };
    relabel(Some("Second"), Some(picture.clone()));
    let next = App::start(app.scene().copied());
    let account = next.launcher().account("coyote").unwrap();
    assert_eq!(account.shown_name(), "Second");
    assert_eq!(account.name, "Name of coyote");
    assert!(account.own_picture.is_some());

    relabel(None, None);
    let next = App::start(app.scene().copied());
    let account = next.launcher().account("coyote").unwrap();
    assert_eq!((&account.label, &account.own_picture), (&None, &None));
    let folder = app.scene().app().join("Pictures").join(KEY);
    assert_eq!(fs::read_dir(folder).unwrap().count(), 0);

    // It can still be left and come back to.
    app.add("grizzly");
    app.desk.cancel_edit();
    assert_eq!(app.lost_logins(), [""; 0]);
}

/// The button of every problem that a job can stop with, and where it leads.
#[test]
fn every_problem_has_its_way_on() {
    let same = r#"Switch("coyote", None)"#;
    for (moment, problem) in [
        ("check", Problem::GameRuns),
        ("check", Problem::ProgramOpen("A game".into())),
        ("check", Problem::FullScreen),
        ("check", Problem::GameNoticesKeys),
        ("close", Problem::DidNotClose(vec![])),
        ("write", Problem::SwitchFailed),
    ] {
        let mut app = App::with_two_accounts(PLAIN);
        app.scene().plan(moment, stop_with(problem.clone()));
        app.switch("coyote");
        assert_eq!(app.asked(), format!("{}, then {same}", problem.code()));
        assert_eq!(app.state(), "grizzly", "{problem:?}");
        app.yes();
        assert_eq!(app.asked(), "nothing", "{problem:?}");
        assert_eq!(app.state(), "coyote", "{problem:?}");
        assert_eq!(app.lost_logins(), [""; 0], "{problem:?}");
    }
}

#[test]
fn a_problem_that_cannot_be_answered_changes_nothing() {
    for (problem, before) in [
        (
            "XboxGameRuns",
            (|scene| scene.plan("check", stop_with(Problem::XboxGameRuns))) as fn(&Scene),
        ),
        ("OpenForOtherUser", open_for_other_user),
        ("BusyForOtherUser", |scene| scene.pc.set_job_elsewhere(true)),
        ("DiskFull", |scene| scene.pc.set_free_space(10)),
    ] {
        let mut app = App::with_two_accounts(PLAIN);
        before(app.scene());
        app.switch("coyote");
        assert!(app.asked().starts_with(problem), "{}", app.asked());
        app.no();
        assert_eq!(app.asked(), "nothing");
        assert_eq!(app.state(), "grizzly");
        assert_eq!(app.launcher().signed_in.as_deref(), Some("grizzly"));
    }
}

#[test]
fn a_launcher_that_does_not_start_is_only_opened_again() {
    let mut app = App::with_two_accounts(PLAIN);
    app.scene().plan("start", stop_with(Problem::DidNotStart));
    app.switch("coyote");
    assert_eq!(app.asked(), r#"DidNotStart, then Open(Some("coyote"))"#);
    assert!(!app.scene().is_open());
    app.yes();
    assert_eq!(app.asked(), "nothing");
    assert!(app.scene().is_open());
    assert_eq!(app.state(), "coyote");
}

#[test]
fn a_missing_launcher_asks_for_its_program() {
    let mut app = App::with_two_accounts(PLAIN);
    let program = app.scene().launcher().join(PROGRAM);
    fs::remove_file(&program).unwrap();
    app.switch("coyote");
    assert_eq!(
        app.asked(),
        r#"LauncherNotFound, then Switch("coyote", None)"#
    );
    assert_eq!(app.desk.misses_program(), Some(KEY));
    app.yes();
    assert_eq!(
        app.asked(),
        r#"LauncherNotFound, then Switch("coyote", None)"#
    );
    fs::write(program, "").unwrap();
    app.yes();
    assert_eq!(app.state(), "coyote");
}

#[test]
fn a_launcher_is_hidden_and_shown_but_never_the_last_one() {
    let app = App::with_two_accounts(PLAIN);
    let row = |app: &App| {
        let rows = app.real.content().all_launchers;
        rows.iter()
            .map(|row| (row.id.clone(), row.found, row.shown))
            .collect::<Vec<_>>()
    };
    assert_eq!(row(&app), [(KEY.into(), true, true)]);
    assert!(app.real.show_launcher(KEY, false).is_err());
    assert_eq!(row(&app), [(KEY.into(), true, true)]);

    let is_shown = |app: &App, key: &str| {
        let system: Arc<dyn System> = app.scene().pc.clone();
        let jobs = raswitcher::real::jobs(&system).unwrap();
        jobs.settings.read().unwrap().launchers[key].shown
    };
    // The user chooses the program of another launcher, which shows it.
    app.real.use_program("Steam", "steam.exe".into()).unwrap();
    assert!(is_shown(&app, "Steam"));
    app.real.show_launcher(KEY, false).unwrap();
    assert!(!is_shown(&app, KEY));
    app.real.show_launcher(KEY, true).unwrap();
    assert!(is_shown(&app, KEY));
    assert_eq!(app.lost_logins_of_a_new_start(), [""; 0]);
}

#[test]
fn administrator_rights_are_asked_for_once_and_the_app_ends() {
    let stops = || {
        let app = App::with_two_accounts(PLAIN);
        app.scene()
            .plan("close", stop_with(Problem::RunsAsAdministrator));
        app
    };
    let mut app = stops();
    app.scene().pc.set_rights(false, true);
    app.switch("coyote");
    assert_eq!(
        app.asked(),
        r#"RunsAsAdministrator, then Switch("coyote", None)"#
    );
    app.yes();
    assert!(app.desk.is_over());
    // The new copy does the same job.
    let request = raswitcher::real::jobs(&(app.scene().pc.clone() as Arc<dyn System>))
        .unwrap()
        .take_pending()
        .unwrap()
        .unwrap();
    app.scene().pc.set_rights(true, true);
    let job = app.real.job_of(request);
    let mut elevated = App {
        real: Arc::new(real(app.scene())),
        ..app
    };
    let (sender, reports) = mpsc::channel();
    elevated.desk = Desk::new(elevated.real.clone(), sender, || {});
    elevated.reports = reports;
    elevated.desk.do_only(Some(job));
    elevated.finish();
    assert!(elevated.desk.is_over(), "{}", elevated.asked());
    assert_eq!(elevated.state(), "coyote");

    // The user says no when Windows asks.
    let mut app = stops();
    let refuse = |_: &_| Err(Problem::AdministratorRefused.into());
    app.scene().pc.before(Call::RestartAsAdministrator, refuse);
    app.scene().pc.set_rights(false, true);
    app.switch("coyote");
    app.yes();
    assert!(app.asked().starts_with("AdministratorRefused"));
    assert_eq!(app.state(), "grizzly");

    let mut app = stops();
    app.scene().pc.set_rights(false, false);
    app.switch("coyote");
    assert!(app.asked().starts_with("NotAnAdministrator"));
    assert!(!app.desk.is_over());
    assert!(!app.scene().app().join("pending.json").exists());
    assert_eq!(app.state(), "grizzly");
}

#[test]
fn an_account_that_did_not_come_back_is_put_back_later() {
    let mut app = App::with_two_accounts(PLAIN);
    // The way back is tried three times.
    for time in ["", " 2", " 3", " 4"] {
        let moment = format!("write after registry{time}");
        app.scene().plan(&moment, stop_with(Problem::SwitchFailed));
    }
    app.scene().plan("check", stop_with(Problem::GameRuns));
    app.switch("coyote");
    app.yes();
    assert_eq!(
        app.asked(),
        r#"PreviousNotPutBack, then PutBack(Some("grizzly"))"#
    );
    assert_eq!(app.previous(), Some("Name of grizzly"));
    // Yes to the game was only for the switch.
    let Mode::Asking(asking) = &app.desk.mode else {
        unreachable!()
    };
    let Asking::Stopped(trouble) = &**asking else {
        unreachable!()
    };
    assert!(!trouble.again.answers.agreed(&Problem::GameRuns));
    app.no();
    assert!(app.has_note());

    // The next job, whatever it is, asks first.
    app.switch("coyote");
    assert_eq!(app.asked(), r#"Interrupted, then PutBack(Some("grizzly"))"#);
    app.yes();
    assert_eq!(app.state(), "grizzly");
    assert!(!app.has_note());
    assert_eq!(app.lost_logins(), [""; 0]);
}

/// The app was ended while it wrote the login of Coyote.
fn interrupted() -> World {
    let mut app = App::with_two_accounts(PLAIN);
    app.scene().plan("write after registry", end_app);
    app.switch("coyote");
    app.scene().take_copy()
}

#[test]
fn an_interrupted_job_is_put_right_at_the_start() {
    let mut app = App::start(interrupted());
    assert!(
        matches!(&app.desk.mode, Mode::Working(w) if w.job.task == Task::PutBack(Some("grizzly".into())))
    );
    app.finish();
    assert_eq!(
        app.note(),
        "The last switch was interrupted. You are signed in as Name of grizzly again."
    );
    assert_eq!(app.state(), "grizzly");
    assert!(!app.has_note());
    assert_eq!(app.lost_logins(), [""; 0]);
}

#[test]
fn a_launcher_that_was_used_since_is_asked_about() {
    for yes in [true, false] {
        let world = interrupted();
        world.scene.open_launcher();
        let mut app = App::start(world);
        app.finish();
        assert_eq!(app.asked(), r#"Interrupted, then PutBack(Some("grizzly"))"#);
        assert_eq!(app.previous(), Some("Name of grizzly"));
        let before = app.state();
        if yes {
            app.yes();
            assert_eq!(app.state(), "grizzly");
        } else {
            app.no();
            assert_eq!(app.state(), before);
        }
        assert!(!app.has_note());
        assert_eq!(app.asked(), "nothing");
        // It never asks twice.
        let next = App::start(app.scene().copied());
        assert_eq!(next.asked(), "nothing");
    }
}

#[test]
fn a_damaged_note_is_asked_about_as_well() {
    let world = interrupted();
    fs::write(world.scene.app().join("switch.json"), "{").unwrap();
    let mut app = App::start(world);
    app.finish();
    assert_eq!(app.asked(), "Interrupted, then PutBack(None)");
    app.no();
    assert!(!app.has_note());
}

#[test]
fn data_from_a_newer_version_is_never_written() {
    for name in ["settings.json", "accounts.json"] {
        let world = App::with_two_accounts(PLAIN).scene().copied();
        let path = world.scene.app().join(name);
        let newer = r#"{"version": 2, "new": true}"#;
        fs::write(&path, newer).unwrap();
        let mut app = App::start(world);
        assert!(app.asked().starts_with("DataFromNewerVersion"));
        app.real.remember(KEY, Some(WindowPlace::default()));
        let _ = app.real.save_settings(Settings::default());
        let _ = app.real.clear_stats();
        app.real.read_again();
        assert_eq!(fs::read_to_string(path).unwrap(), newer);
        app.no();
        assert!(app.desk.is_over());
    }
}

#[test]
fn a_file_that_cannot_be_read_for_a_moment_loses_nothing() {
    let mut app = App::with_two_accounts(PLAIN);
    let path = app.scene().app().join("accounts.json");
    let good = fs::read(&path).unwrap();
    // A folder in its place cannot be read as a file, but nothing says that it is damaged.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    app.real.read_again();
    app.desk.report(Report::Read);
    assert_eq!(app.names(), ["Name of grizzly", "Name of coyote"]);
    app.switch("coyote");
    assert_ne!(app.asked(), "nothing");
    assert_eq!(app.state(), "grizzly");

    let next = App::start(app.scene().copied());
    assert!(next.asked().starts_with("AccountListUnreadable"));

    fs::remove_dir(&path).unwrap();
    fs::write(&path, good).unwrap();
    app.no();
    app.real.read_again();
    app.desk.report(Report::Read);
    assert_eq!(app.launcher().signed_in.as_deref(), Some("grizzly"));
    assert_eq!(app.lost_logins(), [""; 0]);
}

#[test]
fn a_damaged_list_comes_back_from_its_last_good_copy() {
    let app = App::with_two_accounts(PLAIN);
    fs::write(app.scene().app().join("accounts.json"), "{").unwrap();
    app.real.read_again();
    let next = App::start(app.scene().copied());
    assert!(
        next.names().contains(&"Name of coyote"),
        "{:?}",
        next.names()
    );
}

fn damage_list_and_copy(world: &World) {
    for name in ["accounts.json", "accounts.last.json"] {
        fs::write(world.scene.app().join(name), "{").unwrap();
    }
}

#[test]
fn a_lost_list_is_reported_until_there_is_a_new_one() {
    let world = App::with_two_accounts(PLAIN).scene().copied();
    damage_list_and_copy(&world);
    for _ in 0..2 {
        let mut app = App::start(world.scene.copied());
        assert_eq!(app.asked(), "AccountListLost, then LeaveIt");
        app.no();
        assert_eq!(app.asked(), "nothing");
        assert_eq!(app.state(), "grizzly", "nobody is signed out");
    }

    let mut app = App::start(world);
    app.no();
    app.add("bulldog");
    app.desk.cancel_edit();
    let next = App::start(app.scene().copied());
    assert_eq!(next.asked(), "nothing");
    assert!(next.names().contains(&"Name of bulldog"));
    let damaged = next.scene().app().join("accounts.damaged.json");
    assert_eq!(fs::read_to_string(damaged).unwrap(), "{");
}

/// A power cut in the middle of a switch can damage the list as well.
#[test]
fn a_lost_list_is_reported_after_an_interrupted_job() {
    let world = interrupted();
    damage_list_and_copy(&world);
    let mut app = App::start(world);
    assert!(matches!(&app.desk.mode, Mode::Working(_)));
    app.finish();
    assert_eq!(app.state(), "grizzly");
    assert!(!app.has_note());
    assert_eq!(app.asked(), "AccountListLost, then LeaveIt");
    app.no();
    assert_eq!(app.asked(), "nothing");
}

/// Leaving the app waits for the job. Whatever the step, no login is lost.
#[test]
fn the_app_ends_only_after_its_job() {
    let steps = [
        Step::Checking,
        Step::Closing,
        Step::Saving,
        Step::Writing,
        Step::Starting,
        Step::Confirming,
    ];
    for step in steps {
        let mut app = App::with_two_accounts(PLAIN);
        app.desk.switch("coyote");
        while !matches!(&app.desk.mode, Mode::Working(w) if w.step == Some(step)) {
            app.next();
        }
        app.desk.quit();
        app.finish();
        assert!(app.desk.is_over(), "{step:?}");
        assert!(!app.has_note(), "{step:?}");
        let mut next = App::start(app.scene().copied());
        assert_eq!(next.asked(), "nothing", "{step:?}");
        let state = next.state();
        assert!(
            ["coyote", "grizzly"].contains(&&*state),
            "{step:?}: {state}"
        );
        assert_eq!(next.lost_logins(), [""; 0], "{step:?}");
    }

    // Waiting for a sign-in counts as cancelled.
    let mut app = App::with_two_accounts(PLAIN);
    app.desk.add();
    app.desk.quit();
    assert!(!app.desk.is_over());
    while app.desk.working() {
        let report = app.reports.recv_timeout(Duration::from_secs(20));
        app.desk.report(report.unwrap());
    }
    assert!(app.desk.is_over());
    assert_eq!(app.state(), "grizzly");

    // The user opens the window again before that.
    let mut app = App::with_two_accounts(PLAIN);
    app.desk.switch("coyote");
    app.desk.quit();
    app.desk.stay();
    app.finish();
    assert!(!app.desk.is_over());
}

#[test]
fn the_settings_and_the_last_place_are_kept() {
    let app = App::with_two_accounts(PLAIN);
    let settings = Settings {
        warn_days: 30,
        on_close: OnClose::Quit,
        start_with_windows: true,
        stats: false,
        ..Settings::default()
    };
    app.real.save_settings(settings).unwrap();
    assert!(autostart::starts_with_windows(&*app.scene().pc).unwrap());
    let place = WindowPlace {
        x: 10,
        y: 20,
        width: 800,
        height: 600,
    };
    app.real.remember(KEY, Some(place));
    app.real.remember(KEY, None);
    let next = App::start(app.scene().copied());
    assert_eq!(next.real.opened_last(), (Some(KEY.into()), Some(place)));
    let kept = next.real.content().settings.unwrap();
    assert_eq!((kept.warn_days, kept.on_close), (30, OnClose::Quit));
    assert!(!kept.stats);
}

#[test]
fn the_stats_are_counted_and_cleared() {
    let mut app = App::with_two_accounts(PLAIN);
    app.switch("coyote");
    app.desk.open_page(Page::Stats);
    assert_eq!(app.desk.content.total_switches(), 1);
    app.desk.clear_stats();
    app.desk.clear_stats();
    assert_eq!(app.desk.content.total_switches(), 0);
    let next = App::start(app.scene().copied());
    assert_eq!(next.desk.content.total_switches(), 0);
}

#[test]
fn the_log_names_no_account() {
    let mut app = App::with_two_accounts(PLAIN);
    app.scene().plan("write", fail(ACCESS_DENIED));
    app.switch("coyote");
    let logs = app.scene().app().join("Logs");
    for file in fs::read_dir(logs).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(!text.is_empty());
        for private in ["coyote", "grizzly", "Name of", "tmp"] {
            assert!(!text.contains(private), "{private}");
        }
    }
}

/// How many pictures were loaded while the window was open.
fn load_pictures(app: &App) -> usize {
    let loaded = Cell::new(0);
    app.real
        .load_pictures(&|| true, &|| loaded.set(loaded.get() + 1));
    loaded.get()
}

fn has_picture(app: &App, user: &str) -> bool {
    let content = app.real.content();
    let account = content.launcher(KEY).and_then(|l| l.account(user));
    account.unwrap().picture.is_some()
}

#[test]
fn a_missing_picture_is_loaded_and_stays() {
    let world = World::new(PLAIN);
    let url = save_with_picture(&world.scene, KEY, "coyote");
    // This launcher is not in the window.
    save_with_picture(&world.scene, "Ubisoft", "grizzly");
    world.scene.pc.answer(&url, png([255, 0, 0, 255]));
    let app = App::start(world);
    assert!(!has_picture(&app, "coyote"));
    assert_eq!(load_pictures(&app), 1);
    assert!(has_picture(&app, "coyote"));
    assert_eq!(load_pictures(&app), 0);
    assert_eq!(app.scene().pc.asked(), [url]);
    app.real.read_again();
    assert!(has_picture(&app, "coyote"));
    let next = App::start(app.scene().copied());
    assert!(has_picture(&next, "coyote"));
}

#[test]
fn a_picture_that_failed_is_tried_again_after_the_next_start() {
    let world = World::new(PLAIN);
    let first = save_with_picture(&world.scene, KEY, "coyote");
    let second = save_with_picture(&world.scene, KEY, "grizzly");
    world.scene.pc.answer(&second, png([255, 0, 0, 255]));
    let app = App::start(world);
    assert_eq!(load_pictures(&app), 1);
    assert!(!has_picture(&app, "coyote") && has_picture(&app, "grizzly"));
    app.scene().pc.answer(&first, png([255, 0, 0, 255]));
    assert_eq!(load_pictures(&app), 0);
    assert_eq!(app.scene().pc.asked(), [&*first, &*second]);
    // The user sees nothing of it, and the log names only the launcher.
    assert_eq!(app.asked(), "nothing");
    let log = app.scene().app().join("Logs/raswitcher.log");
    let log = fs::read_to_string(log).unwrap();
    assert!(log.contains("picture_not_loaded") && log.contains(KEY));
    assert!(!log.contains("coyote") && !log.contains("https"));

    let next = App::start(app.scene().copied());
    next.scene().pc.answer(&first, png([255, 0, 0, 255]));
    assert_eq!(load_pictures(&next), 1);
    assert!(has_picture(&next, "coyote"));
}

#[test]
fn the_app_does_not_go_online_without_need_or_right() {
    let world = World::new(PLAIN);
    let url = save_with_picture(&world.scene, KEY, "coyote");
    world.scene.pc.answer(&url, png([255, 0, 0, 255]));
    let app = App::start(world);
    let pc = &app.scene().pc;
    pc.set_rights(true, true);
    assert_eq!(load_pictures(&app), 0);
    pc.set_rights(false, true);
    pc.set_online(false);
    assert_eq!(load_pictures(&app), 0);
    pc.set_online(true);
    app.real.load_pictures(&|| false, &|| panic!("loaded"));
    assert!(pc.asked().is_empty());
    // None of this counts as a failed try.
    assert_eq!(load_pictures(&app), 1);
}
