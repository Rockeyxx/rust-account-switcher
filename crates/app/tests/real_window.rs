//! The window, the icon next to the clock and a second copy, with the real backend and a made-up
//! launcher. The window has an event loop here, so there is only one test: a process has one.

mod shared;
#[path = "shared/web_pictures.rs"]
mod web_pictures;

use std::{
    cell::Cell,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions};
use raswitcher::{
    start::Message,
    ui::{Mode, State},
    views::{OnClose, Settings},
    window::{Opening, Window},
};
use raswitcher_core::{error::Problem, os::fake::Call};
use shared::{
    PLAIN,
    made_up::{KEY, Scene, World, stop_with},
    real,
};
use slint::{ComponentHandle, Timer, platform::WindowEvent};
use web_pictures::{png, save_with_picture};

fn platform() {
    let options = TestingBackendOptions {
        mock_time: false,
        threading: true,
        renderer_name: Some("software".into()),
    };
    slint::platform::set_platform(Box::new(TestingBackend::new(options))).unwrap();
}

struct App {
    world: World,
    window: Window,
}

impl App {
    fn start(world: World, opening: Opening) -> Self {
        let window = Window::new(Arc::new(real(&world.scene))).unwrap();
        window.begin(opening).unwrap();
        Self { world, window }
    }

    /// Coyote and Grizzly are saved, and Grizzly is signed in.
    fn with_two_accounts() -> Self {
        let world = World::new(PLAIN);
        world.scene.open_launcher();
        let app = Self::start(world, Opening::Window);
        for user in ["coyote", "grizzly"] {
            app.state().invoke_add();
            app.until(|app| app.state().get_waits());
            app.world.scene.pc.pass(Duration::from_secs(1));
            app.world.scene.sign_in(user);
            app.state().invoke_signed_in();
            app.until(|app| app.state().get_mode() == Mode::Edit);
            app.state().invoke_cancel_edit();
        }
        assert_eq!(app.signed_in(), "grizzly");
        app
    }

    fn state(&self) -> State<'_> {
        self.window.ui().global::<State>()
    }

    fn signed_in(&self) -> String {
        self.world.scene.state()
    }

    fn is_open(&self) -> bool {
        self.window.ui().window().is_visible()
    }

    fn close(&self) {
        let window = self.window.ui().window();
        window.dispatch_event(WindowEvent::CloseRequested);
    }

    /// Lets the window work until this is true.
    fn until(&self, reached: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !reached(self) {
            assert!(
                Instant::now() < end,
                "still {:?}",
                self.state().get_status()
            );
            Timer::single_shot(Duration::from_millis(5), || {
                slint::quit_event_loop().unwrap();
            });
            slint::run_event_loop_until_quit().unwrap();
        }
    }

    /// What a second copy of the app hears.
    fn hear(&self, message: Message) -> bool {
        let listener = self.window.listener();
        let (done, answer) = mpsc::channel();
        thread::spawn(move || done.send(listener(message)));
        let heard = Cell::new(None);
        self.until(|_| {
            heard.set(answer.try_recv().ok());
            heard.get().is_some()
        });
        heard.get().unwrap()
    }
}

#[test]
fn the_app_lives_with_its_icon() {
    platform();
    a_switch_from_the_icon_needs_no_window();
    a_second_copy_opens_the_window_of_the_first();
    a_question_waits_until_the_user_opens_the_window();
    leaving_waits_for_the_job();
    pictures_are_loaded_only_while_the_window_is_open();
}

fn a_switch_from_the_icon_needs_no_window() {
    let app = App::with_two_accounts();
    app.close();
    assert!(!app.is_open());
    app.window.switch_from_icon(KEY, "coyote");
    app.until(|app| app.state().get_mode() == Mode::Idle);
    assert_eq!(app.signed_in(), "coyote");
    assert!(!app.is_open());

    // A problem needs an answer.
    let scene = &app.world.scene;
    scene.plan("check", stop_with(Problem::GameRuns));
    scene.moments.lock().unwrap().clear();
    app.window.switch_from_icon(KEY, "grizzly");
    app.until(App::is_open);
    assert_eq!(app.state().get_mode(), Mode::Question);
    // A second click does not begin another job.
    app.close();
    app.window.switch_from_icon(KEY, "grizzly");
    assert!(app.is_open());
    assert_eq!(app.state().get_mode(), Mode::Question);
    assert_eq!(app.signed_in(), "coyote");
}

fn a_second_copy_opens_the_window_of_the_first() {
    let app = App::start(World::new(PLAIN), Opening::Icon);
    assert!(!app.is_open());
    assert!(app.hear(Message::Daily));
    assert!(!app.is_open());
    assert!(app.hear(Message::Show));
    assert!(app.is_open());
    assert!(app.hear(Message::Quit));
    assert!(app.window.is_over());
    assert!(!app.is_open());
    // It cannot open any more, so the new copy has to take over.
    assert!(!app.hear(Message::Show));
    assert!(!app.hear(Message::Daily));
}

fn a_question_waits_until_the_user_opens_the_window() {
    let world = World::new(PLAIN);
    let folder = world.scene.app();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("switch.json"), "{").unwrap();
    let app = App::start(world, Opening::Icon);
    app.until(|app| app.state().get_mode() == Mode::Question);
    assert!(!app.is_open());
    assert!(app.hear(Message::Show));
    assert!(app.is_open());
    assert_eq!(app.state().get_mode(), Mode::Question);
}

fn leaving_waits_for_the_job() {
    let app = App::with_two_accounts();
    app.window.changer()(&|desk| {
        desk.change_settings(Settings {
            on_close: OnClose::Quit,
            ..Settings::default()
        });
    });
    let (go_on, wait) = mpsc::channel::<()>();
    let scene = &app.world.scene;
    scene.moments.lock().unwrap().clear();
    scene.plan("write", move |_| {
        let _ = wait.recv();
        Ok(())
    });
    app.state().invoke_switch_to("coyote".into());
    let writes = |scene: &Scene| scene.moments.lock().unwrap().iter().any(|m| m == "write");
    app.until(|app| writes(&app.world.scene));
    app.close();
    assert!(!app.is_open());
    assert!(app.hear(Message::Quit));
    assert!(!app.window.is_over(), "the login is half written");
    go_on.send(()).unwrap();
    app.until(|app| app.window.is_over());
    assert_eq!(app.signed_in(), "coyote");
}

fn pictures_are_loaded_only_while_the_window_is_open() {
    let world = World::new(PLAIN);
    let scene = world.scene.clone();
    let urls = ["coyote", "grizzly"].map(|user| save_with_picture(&scene, KEY, user));
    for url in &urls {
        scene.pc.answer(url, png([255, 0, 0, 255]));
    }
    // The first download waits until the test lets it go on.
    let (begun, begins) = mpsc::channel();
    let (go_on, wait) = mpsc::channel::<()>();
    scene.pc.before(Call::Get, move |_| {
        let _ = begun.send(());
        let _ = wait.recv();
        Ok(())
    });
    let shown = |app: &App| {
        let count = Cell::new(0);
        app.window.changer()(&|desk| {
            let accounts = &desk.launcher().unwrap().accounts;
            count.set(accounts.iter().filter(|a| a.picture.is_some()).count());
        });
        count.get()
    };
    let app = App::start(world, Opening::Icon);
    assert!(app.hear(Message::Daily));
    assert!(begins.recv_timeout(Duration::from_millis(200)).is_err());

    assert!(app.hear(Message::Show));
    begins.recv_timeout(Duration::from_secs(20)).unwrap();
    app.close();
    go_on.send(()).unwrap();
    assert!(begins.recv_timeout(Duration::from_millis(200)).is_err());
    assert_eq!((shown(&app), scene.pc.asked().len()), (0, 1));

    // From here on no download waits.
    drop(go_on);
    assert!(app.hear(Message::Show));
    app.until(|app| shown(app) == 2);
    assert_eq!(scene.pc.asked().len(), 3);
}
