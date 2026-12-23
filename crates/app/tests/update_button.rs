//! The way of an update through the window: the daily look, the button, the display and the note at
//! the next start. The PC and GitHub are made up. `tests/update.rs` tests the update itself.

#[path = "update/github.rs"]
#[allow(dead_code)]
mod github;
mod shared;

use std::{
    fs,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use github::{BY_MAIN, INSTALLER, LATEST, MAIN, NAME, SPARE, answer, both, offer};
use raswitcher::{
    clock::PcClock,
    desk::{Asking, Desk, Mode},
    pictures::Picture,
    real::Real,
    update::{Source, Step, Version},
    views::{Content, Settings},
    worker::{Address, Backend, Done, Job, Nothing, Report, Stopped, Talk, Task},
};
use raswitcher_core::{
    error::{Problem, Result},
    os::{
        Clock,
        fake::{Call, Fake},
    },
    settings,
};
use shared::{PLAIN, made_up::World, real};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn new_version() -> Version {
    Version::parse("1.2.3").unwrap()
}

/// GitHub has version 1.2.3, which is newer than any version of today.
fn world() -> World {
    let world = World::new(PLAIN);
    offer(&world.scene.pc, INSTALLER, BY_MAIN);
    world
}

/// A start of the app that offers updates.
fn start(world: &World) -> Real {
    real(&world.scene).with_updates(Some(Source::new([MAIN, SPARE]).unwrap()))
}

fn pc(world: &World) -> &Fake {
    &world.scene.pc
}

fn change_settings(world: &World, change: impl FnOnce(&mut settings::Settings)) {
    let system: Arc<dyn raswitcher_core::os::System> = world.scene.pc.clone();
    let jobs = raswitcher::real::jobs(&system).unwrap();
    jobs.settings.change(change).unwrap();
}

fn log(world: &World) -> String {
    fs::read_to_string(world.scene.app().join("Logs/raswitcher.log")).unwrap_or_default()
}

struct App {
    desk: Desk,
    reports: mpsc::Receiver<Report>,
}

impl App {
    fn new(backend: impl Backend + 'static) -> Self {
        let (sender, reports) = mpsc::channel();
        let mut desk = Desk::new(Arc::new(backend), sender, || {});
        desk.begin();
        Self { desk, reports }
    }

    fn next(&mut self) {
        let report = self.reports.recv_timeout(Duration::from_secs(20));
        self.desk.report(report.expect("something happens"));
    }

    fn finish(&mut self) {
        while self.desk.working() {
            self.next();
        }
    }

    /// Lets the update run until it is at this step.
    fn until(&mut self, step: Step) {
        loop {
            match &self.desk.mode {
                Mode::Working(working) if working.update == Some(step) => return,
                Mode::Working(_) => self.next(),
                _ => panic!("the update has ended before {step:?}"),
            }
        }
    }

    fn problem(&self) -> &Problem {
        match &self.desk.mode {
            Mode::Asking(asking) => match &**asking {
                Asking::Stopped(trouble) => &trouble.problem,
                _ => panic!("another question"),
            },
            _ => panic!("no question, but {:?}", self.desk.note),
        }
    }
}

// Looking

#[test]
fn the_app_looks_once_a_day_and_keeps_what_it_has_found() {
    let world = world();
    let app = start(&world);
    assert_eq!(app.content().update, None);
    assert!(app.look_for_update());
    assert_eq!(app.content().update, Some(new_version()));

    // Neither the same copy nor the next one asks again on this day.
    assert!(!app.look_for_update());
    app.read_again();
    assert_eq!(app.content().update, Some(new_version()));
    let app = start(&world);
    assert_eq!(app.content().update, Some(new_version()));
    assert!(!app.look_for_update());
    assert_eq!(pc(&world).asked(), [LATEST]);

    // The version was withdrawn.
    pc(&world).answer(LATEST, answer("v0.0.1", &both()));
    pc(&world).pass(DAY);
    assert!(app.look_for_update());
    assert_eq!(app.content().update, None);
    assert_eq!(pc(&world).asked(), [LATEST, LATEST]);
}

#[test]
fn a_failed_look_waits_for_the_next_day_and_is_in_the_log() {
    let world = world();
    let app = start(&world);
    app.look_for_update();
    pc(&world).pass(DAY);
    pc(&world).answer(LATEST, "<html>");
    app.look_for_update();
    assert_eq!(app.content().update, Some(new_version()));
    assert!(log(&world).contains("look_for_update"), "{}", log(&world));
    app.look_for_update();
    assert_eq!(pc(&world).asked().len(), 2);
}

/// Without the project's keys nothing may ever reach the button.
#[test]
fn a_build_without_keys_offers_nothing() {
    let world = world();
    change_settings(&world, |settings| {
        settings.update_version = Some("1.2.3".into());
    });
    let backend = real(&world.scene).with_updates(None);
    assert!(!backend.look_for_update());
    backend.read_again();
    assert_eq!(backend.content().update, None);

    let mut app = App::new(backend);
    app.desk.update();
    assert!(!app.desk.working());
    assert!(pc(&world).asked().is_empty());
}

/// The copy that does one job with these rights must not use up the look of this day.
#[test]
fn a_copy_with_administrator_rights_leaves_the_look_to_the_next_one() {
    let world = world();
    pc(&world).set_rights(true, true);
    let app = start(&world);
    assert!(!app.look_for_update());
    assert!(pc(&world).asked().is_empty());
    pc(&world).set_rights(false, true);
    let app = start(&world);
    assert!(app.look_for_update());
    pc(&world).set_rights(true, true);
    assert_eq!(start(&world).content().update, None);
}

/// GitHub does not answer until the test lets it.
struct SlowNetwork {
    rest: Nothing,
    answer: Mutex<mpsc::Receiver<()>>,
}

impl Backend for SlowNetwork {
    fn clock(&self) -> &dyn Clock {
        self.rest.clock()
    }

    fn content(&self) -> Content {
        self.rest.content()
    }

    fn relabel(&self, _: &Address, _: Option<String>, _: Option<Picture>) -> Result<()> {
        Ok(())
    }

    fn save_settings(&self, _: Settings) -> Result<()> {
        Ok(())
    }

    fn clear_stats(&self) -> Result<()> {
        Ok(())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        None
    }

    fn look_for_update(&self) -> bool {
        self.answer.lock().unwrap().recv().is_ok()
    }

    fn run(&self, _: &Job, _: &Talk) -> Result<Done, Stopped> {
        Ok(Done::Nothing)
    }
}

#[test]
fn a_slow_look_does_not_hold_up_a_job() {
    let (go_on, answer) = mpsc::channel();
    let mut app = App::new(SlowNetwork {
        rest: Nothing(PcClock::new(0)),
        answer: Mutex::new(answer),
    });
    app.desk.look_for_update();
    app.desk.do_only(Some(Job {
        launcher: String::new(),
        task: Task::Open(None),
        answers: Default::default(),
    }));
    app.finish();
    go_on.send(()).unwrap();
    app.next();
}

// Installing

#[test]
fn the_button_installs_the_update_and_ends_the_app() {
    let world = world();
    let mut app = App::new(start(&world));
    app.desk.look_for_update();
    app.next();
    assert_eq!(app.desk.content.update, Some(new_version()));

    app.desk.update();
    let mut lit = 0;
    for step in [
        Step::Downloading(new_version()),
        Step::Checking,
        Step::Installing,
    ] {
        app.until(step);
        let Mode::Working(working) = &app.desk.mode else {
            unreachable!()
        };
        assert!(working.lit > lit && !working.waits());
        lit = working.lit;
    }
    assert!(!app.desk.is_over());
    app.finish();
    assert!(app.desk.is_over());
    let started = pc(&world).started();
    assert_eq!(started.len(), 1);
    assert!(started[0].program.ends_with(NAME));
}

#[test]
fn a_newer_version_than_the_one_on_the_button_is_named() {
    let world = world();
    change_settings(&world, |settings| {
        settings.update_version = Some("1.2.0".into());
    });
    let mut app = App::new(start(&world));
    app.desk.update();
    app.until(Step::Downloading(new_version()));
    let Mode::Working(working) = &app.desk.mode else {
        unreachable!()
    };
    assert_eq!(working.job.task, Task::Update(new_version()));
}

#[test]
fn a_failed_download_can_be_tried_again() {
    let world = world();
    let backend = start(&world);
    backend.look_for_update();
    let mut app = App::new(backend);
    pc(&world).answer(LATEST, "<html>");
    app.desk.update();
    app.finish();
    assert_eq!(*app.problem(), Problem::UpdateNotDownloaded);
    assert!(!app.desk.is_over());
    assert!(log(&world).contains("doing=\"update\""), "{}", log(&world));

    offer(pc(&world), INSTALLER, BY_MAIN);
    app.desk.yes();
    app.finish();
    assert!(app.desk.is_over());
    assert_eq!(pc(&world).started().len(), 1);
}

#[test]
fn an_installer_that_does_not_start_is_told_and_can_be_tried_again() {
    let world = world();
    let backend = start(&world);
    backend.look_for_update();
    let mut app = App::new(backend);
    pc(&world).fail(Call::Start, 1, 5);
    app.desk.update();
    app.finish();
    assert_eq!(*app.problem(), Problem::UpdateNotInstalled);
    assert!(!app.desk.is_over());

    app.desk.yes();
    app.finish();
    assert!(app.desk.is_over());
    assert_eq!(pc(&world).started().len(), 1);
}

#[test]
fn an_update_that_is_not_genuine_is_told_and_not_started() {
    let world = world();
    let backend = start(&world);
    backend.look_for_update();
    offer(pc(&world), b"something else", BY_MAIN);
    let mut app = App::new(backend);
    app.desk.update();
    app.finish();
    assert_eq!(*app.problem(), Problem::UpdateNotGenuine);
    let line = r#"ignored doing="update" code="UpdateNotGenuine""#;
    assert!(log(&world).contains(line), "{}", log(&world));
    app.desk.no();
    assert!(!app.desk.working() && !app.desk.is_over());
    assert!(pc(&world).started().is_empty());
}

#[test]
fn leaving_the_app_waits_for_the_installer_but_not_for_the_download() {
    let world = world();
    let backend = start(&world);
    backend.look_for_update();
    let mut app = App::new(backend);
    app.desk.update();
    app.desk.quit();
    assert!(!app.desk.is_over());
    app.until(Step::Downloading(new_version()));
    assert!(app.desk.is_over());
    app.until(Step::Checking);
    assert!(!app.desk.is_over());
    app.finish();
    assert!(app.desk.is_over());
}

// The next start

#[test]
fn the_first_start_after_an_update_tells_it_once() {
    let world = world();
    let note = |world: &World| App::new(start(world)).desk.note;
    assert_eq!(note(&world), None, "the first start of all");
    assert_eq!(note(&world), None);
    change_settings(&world, |settings| {
        settings.last_version = Some("0.0.9".into());
    });
    let now = format!("RASwitcher is now version {}.", Version::own());
    assert_eq!(note(&world), Some(now));
    assert_eq!(note(&world), None);
}

#[test]
fn an_interrupted_job_comes_before_the_note() {
    let world = world();
    start(&world).first_note();
    let updated = || {
        change_settings(&world, |settings| {
            settings.last_version = Some("0.0.9".into());
        });
    };
    updated();
    fs::write(world.scene.app().join("switch.json"), "{").unwrap();
    let mut app = App::new(start(&world));
    app.finish();
    assert_eq!(*app.problem(), Problem::Interrupted);
    assert_eq!(app.desk.note, None);
    app.desk.no();
    app.finish();
    let now = format!("RASwitcher is now version {}.", Version::own());
    assert_eq!(app.desk.note.as_ref(), Some(&now));

    // What the job has to say stays, and the note comes at the next start.
    updated();
    app.desk.note = Some("the end of the job".into());
    app.desk.begin();
    assert_eq!(app.desk.note.as_deref(), Some("the end of the job"));
    assert_eq!(App::new(start(&world)).desk.note, Some(now));
}

#[test]
fn the_installer_is_deleted_at_the_next_start() {
    let world = world();
    let folder = world.scene.app().join("Update");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(NAME), INSTALLER).unwrap();
    pc(&world).set_rights(true, true);
    start(&world).empty_update_folder();
    assert!(folder.exists(), "with administrator rights");
    pc(&world).set_rights(false, true);
    start(&world).empty_update_folder();
    assert!(!folder.exists());
}
