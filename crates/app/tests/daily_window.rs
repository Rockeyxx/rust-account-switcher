//! The daily check and the Renew button of a notification, as the window handles them. The window has
//! an event loop here, so there is only one test: a process has one.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
use raswitcher::{
    clock::PcClock,
    pictures::Picture,
    start::Message,
    ui::{Mode, State},
    views::{Account, Content, Kind, Launcher, OnClose, Settings},
    window::{Opening, Window},
    worker::{Address, Backend, Done, Job, Stopped, Talk, Task},
};
use raswitcher_core::{
    error::{Problem, Result},
    os::Clock,
};
use slint::{ComponentHandle, Timer, platform::WindowEvent};
use time::OffsetDateTime;

const STEAM: &str = "Steam";

/// A backend that notes what it hears.
struct Script {
    clock: PcClock,
    /// Whether the check goes on after each look. Without an answer it goes on.
    looks: Mutex<VecDeque<bool>>,
    /// A look renews a login, until the test lets it go on or something else is wanted.
    renews: Mutex<bool>,
    /// The current account of the renewal is not ready yet, so nothing else ends it.
    holds: AtomicBool,
    free: Condvar,
    /// Windows takes its time to make the daily task.
    makes_task: AtomicBool,
    heard: Mutex<Vec<String>>,
    /// What the window has to ask at its beginning.
    first: Mutex<VecDeque<Job>>,
    settings: Mutex<Settings>,
}

impl Script {
    fn new(looks: &[bool]) -> Arc<Self> {
        Arc::new(Self {
            clock: PcClock::new(0),
            looks: Mutex::new(looks.iter().copied().collect()),
            renews: Mutex::default(),
            holds: AtomicBool::default(),
            free: Condvar::new(),
            makes_task: AtomicBool::default(),
            heard: Mutex::default(),
            first: Mutex::default(),
            settings: Mutex::default(),
        })
    }

    fn hears(&self, what: impl Into<String>) {
        self.heard.lock().unwrap().push(what.into());
    }

    fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }

    fn count(&self, what: &str) -> usize {
        self.heard().iter().filter(|heard| *heard == what).count()
    }

    fn quits_on_close(&self) {
        self.settings.lock().unwrap().on_close = OnClose::Quit;
    }

    fn set_renews(&self, renews: bool) {
        *self.renews.lock().unwrap() = renews;
        self.free.notify_all();
    }

    fn is_interrupted(&self) {
        self.first
            .lock()
            .unwrap()
            .push_back(job(Task::PutBack(None)));
    }
}

fn job(task: Task) -> Job {
    Job {
        launcher: STEAM.into(),
        task,
        answers: Default::default(),
    }
}

impl Backend for Script {
    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn content(&self) -> Content {
        let account = |id: &str| Account {
            id: id.into(),
            name: id.into(),
            login: id.into(),
            label: None,
            picture: None,
            own_picture: None,
            last_used: None,
            ends: None,
            uses: 0,
        };
        Content {
            launchers: vec![Launcher {
                id: STEAM.into(),
                name: STEAM.into(),
                kind: Kind::Steam,
                icon: &[],
                accounts: vec![account("grizzly"), account("coyote")],
                signed_in: Some("grizzly".into()),
                switches: 0,
                switch_seconds: 0.0,
            }],
            settings: Some(*self.settings.lock().unwrap()),
            renews: true,
            ..Content::default()
        }
    }

    fn relabel(&self, _: &Address, _: Option<String>, _: Option<Picture>) -> Result<()> {
        Ok(())
    }

    fn save_settings(&self, settings: Settings) -> Result<()> {
        *self.settings.lock().unwrap() = settings;
        Ok(())
    }

    fn clear_stats(&self) -> Result<()> {
        Ok(())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        None
    }

    fn first_job(&self) -> Result<Option<Job>, Problem> {
        self.hears("first job");
        Ok(self.first.lock().unwrap().pop_front())
    }

    fn check_logins(&self, begins: bool, stops: &dyn Fn() -> bool) -> bool {
        self.hears(if begins { "begins" } else { "looks" });
        let mut renews = self.renews.lock().unwrap();
        while *renews && (self.holds.load(Ordering::SeqCst) || !stops()) {
            let waited = self.free.wait_timeout(renews, Duration::from_millis(5));
            renews = waited.unwrap().0;
        }
        self.hears("looked");
        self.looks.lock().unwrap().pop_front().unwrap_or(true)
    }

    fn sync_daily_task(&self) {
        while self.makes_task.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        self.hears("task");
    }

    fn renewal_of(&self, code: &str) -> Option<Job> {
        self.hears(format!("code {code}"));
        (code == "good").then(|| job(Task::Renew(vec!["coyote".into()])))
    }

    fn run(&self, job: &Job, _: &Talk) -> Result<Done, Stopped> {
        self.hears(format!("{:?}", job.task));
        match job.task {
            Task::PutBack(_) if job.answers == Default::default() => {
                Err(Problem::Interrupted.into())
            }
            Task::Renew(_) => Ok(Done::Renewed {
                until: OffsetDateTime::UNIX_EPOCH,
                renewed: vec!["coyote".into()],
                not_needed: vec![],
                failed: vec![],
                refused: vec![],
                early: None,
            }),
            _ => Ok(Done::Nothing),
        }
    }
}

struct App {
    script: Arc<Script>,
    window: Window,
}

impl App {
    fn start(script: &Arc<Script>, opening: Opening) -> Self {
        let window = Window::new(script.clone()).unwrap();
        window.begin(opening).unwrap();
        Self {
            script: script.clone(),
            window,
        }
    }

    fn state(&self) -> State<'_> {
        self.window.ui().global::<State>()
    }

    fn is_open(&self) -> bool {
        self.window.ui().window().is_visible()
    }

    fn close(&self) {
        let window = self.window.ui().window();
        window.dispatch_event(WindowEvent::CloseRequested);
    }

    fn turn(&self) {
        Timer::single_shot(Duration::from_millis(5), || {
            slint::quit_event_loop().unwrap();
        });
        slint::run_event_loop_until_quit().unwrap();
    }

    /// Lets the window work until this is true.
    fn until(&self, reached: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !reached(self) {
            assert!(Instant::now() < end, "heard {:?}", self.script.heard());
            self.turn();
        }
    }

    /// Lets the window finish everything that is on its way.
    fn settle(&self) {
        for _ in 0..20 {
            self.turn();
        }
    }

    fn has_looked(&self, times: usize) {
        self.until(|app| app.script.count("looked") == times);
        self.settle();
    }

    /// What comes a minute later.
    fn minute(&self) {
        self.window.changer()(&|desk| desk.look_at_logins());
    }

    /// What a second copy of the app hears.
    fn hear(&self, message: Message) -> bool {
        let listener = self.window.listener();
        let (done, answer) = mpsc::channel();
        thread::spawn(move || done.send(listener(message)));
        let heard = std::cell::Cell::new(None);
        self.until(|_| {
            heard.set(answer.try_recv().ok());
            heard.get().is_some()
        });
        heard.get().unwrap()
    }
}

#[test]
fn the_daily_check_lives_with_the_window() {
    let options = TestingBackendOptions {
        mock_time: false,
        threading: true,
        renderer_name: Some("software".into()),
    };
    slint::platform::set_platform(Box::new(TestingBackend::new(options))).unwrap();
    without_a_window_the_app_ends_with_the_check();
    an_opened_window_stays_after_the_check();
    quit_completely_ends_a_check();
    the_daily_task_is_made_before_the_app_ends();
    a_running_app_checks_and_goes_on();
    a_question_of_the_check_waits_for_the_window();
    leaving_waits_for_the_current_account();
    a_job_of_the_user_ends_a_renewal();
    the_first_question_waits_for_a_job_of_the_user();
    a_link_renews_only_with_its_code();
    a_link_waits_until_the_app_is_free();
}

fn without_a_window_the_app_ends_with_the_check() {
    let script = Script::new(&[true, true, false]);
    script.is_interrupted();
    let app = App::start(&script, Opening::Daily);
    app.has_looked(1);
    assert!(!app.window.is_over());
    app.minute();
    app.has_looked(2);
    assert!(!app.window.is_over());
    app.minute();
    app.has_looked(3);
    assert!(app.window.is_over());
    assert!(!app.is_open());
    // The interrupted job is for the next start with a window. The task is there already.
    assert_eq!(script.count("first job"), 0);
    assert_eq!(script.count("task"), 0);
    assert_eq!(script.count("begins"), 1);
}

fn an_opened_window_stays_after_the_check() {
    let script = Script::new(&[true, false]);
    script.set_renews(true);
    let app = App::start(&script, Opening::Daily);
    app.until(|app| app.script.count("begins") == 1);
    assert!(app.hear(Message::Show));
    assert!(app.is_open());
    app.settle();
    // The note of the running renewal is not the one of an interrupted job.
    assert_eq!(script.count("first job"), 0);
    script.set_renews(false);
    app.until(|app| app.script.count("first job") == 1);
    app.until(|app| app.script.count("task") > 0);
    app.minute();
    app.has_looked(2);
    assert!(!app.window.is_over());
    assert!(app.is_open());
    app.close();
    assert!(!app.is_open());
    assert!(
        !app.window.is_over(),
        "its icon stays, as after a normal start"
    );
}

fn quit_completely_ends_a_check() {
    let script = Script::new(&[]);
    script.quits_on_close();
    for opening in [Opening::Window, Opening::Daily] {
        let app = App::start(&script, opening);
        assert!(app.hear(Message::Daily));
        app.settle();
        assert!(app.hear(Message::Show));
        app.settle();
        app.close();
        assert!(app.window.is_over(), "the check only waits");
        app.settle();
        assert!(!app.is_open());
    }

    // The current account of a renewal comes first.
    script.set_renews(true);
    script.holds.store(true, Ordering::SeqCst);
    let looked = script.count("looked");
    let app = App::start(&script, Opening::Window);
    app.settle();
    assert!(app.hear(Message::Daily));
    app.settle();
    app.close();
    app.settle();
    assert!(!app.is_open());
    assert!(!app.window.is_over());
    script.holds.store(false, Ordering::SeqCst);
    app.until(|app| app.window.is_over());
    assert_eq!(script.count("looked"), looked + 1);
}

/// Without the task, nothing would start the app again after this.
fn the_daily_task_is_made_before_the_app_ends() {
    let script = Script::new(&[]);
    script.quits_on_close();
    let app = App::start(&script, Opening::Window);
    app.until(|app| app.script.count("task") > 0);
    app.settle();
    let made = script.count("task");
    script.makes_task.store(true, Ordering::SeqCst);
    app.window.changer()(&|desk| {
        let settings = desk.content.settings.unwrap();
        desk.change_settings(Settings {
            warn: true,
            ..settings
        });
    });
    app.close();
    app.settle();
    assert!(!app.is_open());
    assert!(!app.window.is_over());
    script.makes_task.store(false, Ordering::SeqCst);
    app.until(|app| app.window.is_over());
    assert_eq!(script.count("task"), made + 1);
}

fn a_running_app_checks_and_goes_on() {
    let script = Script::new(&[false, false]);
    let app = App::start(&script, Opening::Icon);
    app.until(|app| app.script.count("task") > 0);
    app.minute();
    app.settle();
    assert_eq!(script.count("looks"), 0, "nobody has started a check");
    assert!(app.hear(Message::Daily));
    app.has_looked(1);
    assert!(!app.window.is_over());
    assert!(!app.is_open());
    app.minute();
    app.settle();
    assert_eq!(script.count("looks"), 0);
    // The next day.
    assert!(app.hear(Message::Daily));
    app.has_looked(2);
    assert_eq!(script.count("begins"), 2);
}

fn a_question_of_the_check_waits_for_the_window() {
    let script = Script::new(&[false]);
    let app = App::start(&script, Opening::Icon);
    app.settle();
    script.is_interrupted();
    assert!(app.hear(Message::Daily));
    app.until(|app| app.state().get_mode() == Mode::Question);
    app.settle();
    assert!(!app.is_open());
    assert!(app.hear(Message::Show));
    assert!(app.is_open());
    assert_eq!(app.state().get_mode(), Mode::Question);
}

fn leaving_waits_for_the_current_account() {
    let script = Script::new(&[]);
    script.set_renews(true);
    let app = App::start(&script, Opening::Daily);
    app.until(|app| app.script.count("begins") == 1);
    assert!(app.hear(Message::Quit));
    app.until(|app| app.window.is_over());
    assert_eq!(script.count("looked"), 1);
    assert!(!app.hear(Message::Daily));
}

fn a_job_of_the_user_ends_a_renewal() {
    let script = Script::new(&[]);
    let app = App::start(&script, Opening::Window);
    app.settle();
    script.set_renews(true);
    assert!(app.hear(Message::Daily));
    app.until(|app| app.script.count("begins") == 1);
    script.holds.store(true, Ordering::SeqCst);
    app.state().invoke_switch_to("coyote".into());
    let first = "Finishing a Steam renewal first";
    app.until(|app| app.state().get_status().text == first);
    app.settle();
    assert_eq!(script.count("looked"), 0);
    script.holds.store(false, Ordering::SeqCst);
    let switch = "Switch(\"coyote\", None)";
    app.until(|app| app.script.count(switch) == 1);
    let heard = script.heard();
    let at = |what: &str| heard.iter().position(|heard| heard == what);
    assert!(at("looked") < at(switch), "{heard:?}");
    script.set_renews(false);
    app.until(|app| app.state().get_mode() == Mode::Idle);
}

fn the_first_question_waits_for_a_job_of_the_user() {
    let script = Script::new(&[]);
    script.is_interrupted();
    script.set_renews(true);
    script.holds.store(true, Ordering::SeqCst);
    let app = App::start(&script, Opening::Daily);
    app.until(|app| app.script.count("begins") == 1);
    // The window is opened during a look, and the user switches at once.
    assert!(app.hear(Message::Show));
    app.state().invoke_switch_to("coyote".into());
    script.set_renews(false);
    app.until(|app| app.state().get_mode() == Mode::Question);
    app.settle();
    assert_eq!(app.state().get_mode(), Mode::Question);
    let heard = script.heard();
    let at = |what: &str| heard.iter().position(|heard| heard == what).unwrap();
    assert!(
        at("Switch(\"coyote\", None)") < at("first job"),
        "{heard:?}"
    );
}

fn a_link_renews_only_with_its_code() {
    let script = Script::new(&[]);
    let app = App::start(&script, Opening::Renew("good".into()));
    assert!(app.is_open());
    app.until(|app| app.script.count("Renew([\"coyote\"])") == 1);
    app.until(|app| app.state().get_mode() == Mode::Idle);

    let app = App::start(&script, Opening::Icon);
    assert!(app.hear(Message::Renew("bad".into())));
    app.settle();
    assert!(app.is_open());
    assert_eq!(script.count("code bad"), 1);
    assert_eq!(script.count("Renew([\"coyote\"])"), 1);
}

fn a_link_waits_until_the_app_is_free() {
    // The question about the interrupted job comes first.
    let script = Script::new(&[]);
    script.is_interrupted();
    let app = App::start(&script, Opening::Renew("good".into()));
    app.until(|app| app.state().get_mode() == Mode::Question);
    app.settle();
    assert_eq!(script.count("code good"), 0);
    app.state().invoke_answer(true);
    app.until(|app| app.script.count("Renew([\"coyote\"])") == 1);
    assert_eq!(script.count("code good"), 1);
}
