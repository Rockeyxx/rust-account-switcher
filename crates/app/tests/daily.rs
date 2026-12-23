//! The daily check with the real backend, a made-up Steam and a made-up Windows.

#[allow(dead_code)]
#[path = "../../core/tests/steam/pc.rs"]
mod pc;

use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use pc::{COYOTE, GRIZZLY, Pc, app_folder, lock};
use raswitcher::{
    daily::{Shell, is_needless},
    desk::Desk,
    os::{
        task::TaskError,
        toast::{Toast, ToastAction, ToastError},
    },
    real::Real,
    views::{Renewal, Settings},
    worker::{Backend, Report, Task},
};
use raswitcher_core::{
    accounts::Accounts,
    jobs::Jobs,
    launcher::Launcher,
    os::{Clock, Registry, Screen, System, Value},
    settings::Renew,
    steam::{Steam, root},
};

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;
/// 12 and 40 days after the start of a test.
const IN_12_DAYS: &str = "Sun Jan  3 18:00:03 2027";
const IN_40_DAYS: &str = "Sun Jan 31 18:00:03 2027";
/// 210 days after it.
const LONG: &str = "Tue Jul 20 18:00:03 2027";

/// What Windows was asked to do.
#[derive(Default)]
struct Asked {
    /// Title, text and the code of the Renew button.
    toasts: Vec<(String, String, Option<String>)>,
    /// The picture of the last one.
    picture: Option<PathBuf>,
    tasks: Vec<bool>,
    /// How many of the next notifications fail.
    fails: usize,
    /// What happens right after a notification.
    then: Option<Box<dyn Fn() + Send>>,
}

#[derive(Clone, Default)]
struct Windows(Arc<Mutex<Asked>>);

impl Shell for Windows {
    fn show(&self, toast: &Toast<'_>) -> Result<(), ToastError> {
        let mut asked = self.0.lock().unwrap();
        if asked.fails > 0 {
            asked.fails -= 1;
            return Err(ToastError::Windows { hresult: -1 });
        }
        let code = match &toast.action {
            ToastAction::Renew { code, .. } => Some(code.clone()),
            ToastAction::Open { label } => Some(format!("only opens: {label}")),
            ToastAction::None => None,
        };
        let (title, body) = (toast.title.into(), toast.body.into());
        asked.toasts.push((title, body, code));
        asked.picture = toast.picture.map(Into::into);
        if let Some(then) = &asked.then {
            then();
        }
        Ok(())
    }

    fn sync_task(&self, wanted: bool) -> Result<(), TaskError> {
        self.0.lock().unwrap().tasks.push(wanted);
        Ok(())
    }
}

struct App {
    pc: Pc,
    real: Real,
    windows: Windows,
    stops: Cell<bool>,
}

impl App {
    /// Grizzly is signed in. Coyote's login ends then, and Steam renews it at the next logon.
    fn new(ends: &'static str, renew: Renew) -> Self {
        let pc = Pc::new();
        let mut plan = lock(&pc.plan);
        plan.ends.insert("coyote", ends);
        plan.saves.insert("coyote", (4, LONG));
        drop(plan);
        // Steam writes the date of an account only at its logon.
        let mut pc = pc;
        let saves = std::mem::take(&mut lock(&pc.plan).saves);
        assert_eq!(pc.switch_to(COYOTE), "switched to coyote");
        assert_eq!(pc.switch_to(GRIZZLY), "switched to grizzly");
        lock(&pc.plan).saves = saves;
        pc.jobs
            .settings
            .change(|settings| {
                settings.warn = true;
                settings.renew = renew;
            })
            .unwrap();
        Self::start(pc)
    }

    /// A new start of the app on this PC.
    fn start(pc: Pc) -> Self {
        let windows = Windows::default();
        let make = |system: &Arc<dyn System>, jobs: &Jobs, _: &_| {
            let steam = Steam::new(system.clone(), jobs.folder(), None);
            vec![Box::new(steam) as Box<dyn Launcher>]
        };
        let program = PathBuf::from("raswitcher.exe");
        let real = Real::new(pc.fake.clone(), Box::new(make), program).unwrap();
        Self {
            real: real.with_shell(Box::new(windows.clone())),
            pc,
            windows,
            stops: Cell::new(false),
        }
    }

    /// The daily task starts the check. Says whether it goes on.
    fn begins(&self) -> bool {
        self.real.check_logins(true, &|| self.stops.get())
    }

    /// A minute later.
    fn looks(&self) -> bool {
        self.pc.pass(60);
        self.real.check_logins(false, &|| self.stops.get())
    }

    fn is_needless(&self) -> bool {
        is_needless(&*self.pc.fake, &self.pc.jobs)
    }

    fn goes_away(&self) {
        self.pc.fake.set_screen(Screen::Locked, Duration::ZERO);
    }

    fn comes_back(&self) {
        self.pc.fake.set_screen(Screen::Normal, Duration::ZERO);
    }

    fn asked(&self) -> std::sync::MutexGuard<'_, Asked> {
        self.windows.0.lock().unwrap()
    }

    fn titles(&self) -> Vec<String> {
        self.asked().toasts.iter().map(|t| t.0.clone()).collect()
    }

    fn code(&self) -> String {
        self.asked().toasts.last().unwrap().2.clone().unwrap()
    }

    fn days_of_coyote(&self) -> Option<i64> {
        let accounts = self.pc.jobs.accounts.read().unwrap();
        let ends = accounts.find("Steam", COYOTE).unwrap().ends?;
        Some((ends - self.pc.fake.now()).whole_days())
    }

    /// Steam runs as Grizzly, and no job is open.
    fn is_as_before(&self) -> bool {
        self.pc.selected() == "grizzly"
            && self.pc.is_open()
            && !app_folder(&self.pc.fake).join("switch.json").exists()
    }
}

#[test]
fn a_due_login_is_told_once_a_day_and_its_button_works_once() {
    let app = App::new(IN_12_DAYS, Renew::Off);
    let starts = app.pc.starts();
    assert!(!app.is_needless());
    assert!(!app.begins(), "there is nothing to wait for");
    let (title, body, _) = app.asked().toasts[0].clone();
    assert!(title.ends_with(": 12 days left"), "{title}");
    assert!(body.starts_with("Renew this Steam login before 3 January"));
    assert!(app.is_needless());
    assert!(!app.begins());
    assert_eq!(app.titles().len(), 1);

    // The next day it comes back, and only its own button works.
    let old = app.code();
    app.pc.pass(DAY);
    assert!(!app.is_needless());
    assert!(!app.begins());
    assert_eq!(app.titles().len(), 2);
    assert!(app.real.renewal_of(&old).is_none());
    assert!(app.real.renewal_of("a1B2").is_none());
    let job = app.real.renewal_of(&app.code()).unwrap();
    assert_eq!(job.launcher, "Steam");
    assert_eq!(job.task, Task::Renew(vec![COYOTE.into()]));
    assert!(app.real.renewal_of(&app.code()).is_none());
    assert_eq!(app.pc.starts(), starts, "Steam was left alone");
}

#[test]
fn a_login_that_is_not_due_is_not_told() {
    let app = App::new(IN_40_DAYS, Renew::Off);
    assert!(!app.begins());
    assert_eq!(app.titles(), [""; 0]);
    assert!(app.is_needless());
}

#[test]
fn it_renews_while_the_user_is_away() {
    let app = App::new(IN_40_DAYS, Renew::Away);
    let starts = app.pc.starts();
    assert!(app.begins());
    assert!(app.looks());
    assert_eq!(app.pc.starts(), starts, "the user is there");

    // Without the network, or while a game runs, the moment is wrong.
    app.goes_away();
    app.pc.fake.set_online(false);
    assert!(app.looks());
    app.pc.fake.set_online(true);
    let game = |id| {
        let value = Value::Dword(id);
        app.pc.fake.set_value(&root::key(), "RunningAppID", &value)
    };
    game(440).unwrap();
    assert!(app.looks());
    assert_eq!(app.pc.starts(), starts);
    game(0).unwrap();

    assert!(!app.looks(), "every login is renewed");
    assert_eq!(app.days_of_coyote(), Some(210));
    assert!(app.is_as_before());
    assert_eq!(app.titles(), [""; 0]);
    assert!(app.is_needless());
}

#[test]
fn a_due_login_is_told_and_renewed_later() {
    let app = App::new(IN_12_DAYS, Renew::Away);
    // Also with the warning turned off.
    app.pc.jobs.settings.change(|s| s.warn = false).unwrap();
    assert!(app.begins());
    assert_eq!(app.titles().len(), 1);
    // The task starts again at 16:00, and the check just goes on.
    app.pc.pass(4 * HOUR);
    assert!(app.begins());
    assert_eq!(app.titles().len(), 1);
    app.goes_away();
    assert!(!app.looks());
    assert_eq!(app.days_of_coyote(), Some(210));
    assert!(app.is_as_before());
}

#[test]
fn it_goes_on_after_midnight_and_gives_up_after_23_hours() {
    let app = App::new(IN_40_DAYS, Renew::Away);
    assert!(app.begins());
    app.pc.pass(22 * HOUR);
    assert!(app.looks());
    app.pc.pass(HOUR);
    assert!(!app.looks());
    // The start of the next day begins a new one.
    assert!(!app.is_needless());
    assert!(app.begins());
}

#[test]
fn a_new_day_begins_a_new_check() {
    let app = App::new(IN_12_DAYS, Renew::Away);
    assert!(app.begins());
    app.pc.pass(22 * HOUR);
    assert!(app.begins());
    assert_eq!(app.titles().len(), 2);
    app.pc.pass(22 * HOUR);
    assert!(app.looks(), "its 23 hours begin with the second start");
}

#[test]
fn a_refused_login_is_told_once_and_not_tried_again() {
    let app = App::new(IN_40_DAYS, Renew::Away);
    lock(&app.pc.plan).refused.insert("coyote");
    app.goes_away();
    assert!(!app.begins());
    let starts = app.pc.starts();
    let (title, body, code) = app.asked().toasts[0].clone();
    assert!(title.ends_with(" needs a new sign-in"), "{title}");
    assert_eq!(
        body,
        "Steam refused this saved login. Open RASwitcher to sign in again."
    );
    assert_eq!(code, None);
    assert!(app.is_as_before());
    for _ in 0..3 {
        app.pc.pass(DAY);
        assert!(!app.begins());
    }
    assert_eq!(app.titles().len(), 1);
    assert_eq!(app.pc.starts(), starts);
}

#[test]
fn a_renewal_ends_when_the_user_or_the_app_wants_something_else() {
    // During Steam's update, before anything was closed.
    let app = App::new(IN_40_DAYS, Renew::Away);
    app.goes_away();
    pc_updates(&app.pc);
    let starts = app.pc.starts();
    app.pc.after(300, |fake| {
        fake.set_screen(Screen::Normal, Duration::ZERO);
    });
    assert!(app.begins(), "the check waits for the next chance");
    assert_eq!(app.pc.starts(), starts);
    assert_eq!(app.pc.selected(), "grizzly");
    assert!(app.looks());

    // The app has to end, so nothing begins.
    let app = App::new(IN_40_DAYS, Renew::Away);
    app.goes_away();
    let starts = app.pc.starts();
    app.stops.set(true);
    assert!(app.begins());
    assert_eq!(app.pc.starts(), starts);
    app.comes_back();
}

/// Steam says in its log that it updates itself.
fn pc_updates(pc: &Pc) {
    let line = "Downloading update (0 of 60,001 KB)...";
    pc::log(&pc.fake, "bootstrap_log.txt", line);
}

#[test]
fn a_renewal_without_the_network_rests_before_the_next_try() {
    let app = App::new(IN_40_DAYS, Renew::Away);
    lock(&app.pc.plan).offline = true;
    app.goes_away();
    assert!(app.begins());
    assert_eq!(app.pc.selected(), "grizzly");
    let starts = app.pc.starts();
    for _ in 0..10 {
        assert!(app.looks());
    }
    assert_eq!(app.pc.starts(), starts);
    lock(&app.pc.plan).offline = false;
    app.pc.pass(4 * HOUR);
    assert!(!app.looks());
    assert_eq!(app.days_of_coyote(), Some(210));
}

#[test]
fn a_notification_that_windows_does_not_show_is_tried_again() {
    let app = App::new(IN_12_DAYS, Renew::Off);
    app.asked().fails = 3;
    assert!(app.begins());
    assert!(app.looks());
    assert!(app.looks());
    assert!(!app.looks());
    assert_eq!(app.titles().len(), 1);
    assert!(app.is_needless());

    // It gives up after ten times, but not before the next start.
    let app = App::new(IN_12_DAYS, Renew::Off);
    app.asked().fails = 10;
    assert!(app.begins());
    let looks = (0..60).take_while(|_| app.looks()).count();
    assert_eq!(looks, 9);
    assert_eq!(app.titles().len(), 0);
    assert!(!app.is_needless());
    assert!(!app.begins());
    assert_eq!(app.titles().len(), 1);
}

#[test]
fn without_notifications_it_still_renews() {
    let app = App::new(IN_12_DAYS, Renew::Away);
    app.asked().fails = 100;
    app.goes_away();
    assert!(app.begins());
    let looks = (0..60).take_while(|_| app.looks()).count();
    assert!((9..12).contains(&looks), "{looks}");
    assert_eq!(app.days_of_coyote(), Some(210));

    // The same for a login that needs a new sign-in. The next day tells it.
    let app = App::new(IN_40_DAYS, Renew::Away);
    lock(&app.pc.plan).refused.insert("coyote");
    app.asked().fails = 10;
    app.goes_away();
    assert!(app.begins());
    let looks = (0..60).take_while(|_| app.looks()).count();
    assert!(looks < 12, "{looks}");
    assert_eq!(app.titles(), [""; 0]);
    app.pc.pass(DAY);
    assert!(!app.begins());
    assert_eq!(app.titles().len(), 1);
}

#[test]
fn a_notification_shows_the_picture_of_its_account() {
    let app = App::new(IN_12_DAYS, Renew::Off);
    let steams = pc::steam_folder(&app.pc.fake).join("config/avatarcache");
    fs::create_dir_all(&steams).unwrap();
    for id in [GRIZZLY, COYOTE] {
        fs::write(steams.join(format!("{id}.png")), "picture").unwrap();
    }
    assert!(!app.begins());
    let steams = steams.join(format!("{COYOTE}.png"));
    assert_eq!(app.asked().picture.as_ref(), Some(&steams));

    // The user's own picture comes first, but not without its file.
    let mut file = String::new();
    let set = |accounts: &mut Accounts| {
        let account = accounts.of_mut("Steam").iter_mut().find(|a| a.id == COYOTE);
        let account = account.unwrap();
        account.picture = true;
        file = account.file.clone();
    };
    app.pc.jobs.accounts.change(set).unwrap();
    app.pc.pass(DAY);
    app.begins();
    assert_eq!(app.asked().picture.as_ref(), Some(&steams));
    let own = app.pc.jobs.picture("Steam", &file, true);
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "picture").unwrap();
    app.pc.pass(DAY);
    app.begins();
    assert_eq!(app.asked().picture.as_ref(), Some(&own));
}

/// Without a trace of the try, the next look would begin the same renewal again, every minute.
#[cfg(unix)]
#[test]
fn a_renewal_that_cannot_write_its_file_ends_the_check() {
    use std::os::unix::fs::PermissionsExt;
    let app = App::new(IN_40_DAYS, Renew::Away);
    let folder = app_folder(&app.pc.fake);
    let allow = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    app.goes_away();
    let starts = app.pc.starts();
    allow(0o500);
    let goes_on = app.begins();
    allow(0o700);
    assert!(!goes_on);
    assert_eq!(app.pc.starts(), starts);
    assert_eq!(app.pc.selected(), "grizzly");
    assert!(!app.is_needless(), "the day is not done");
}

#[cfg(unix)]
#[test]
fn a_notification_that_cannot_be_noted_does_not_come_every_minute() {
    use std::os::unix::fs::PermissionsExt;
    let app = App::new(IN_12_DAYS, Renew::Off);
    let folder = app_folder(&app.pc.fake);
    let allow = move |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    let forbid = allow.clone();
    app.asked().then = Some(Box::new(move || forbid(0o500)));
    let goes_on = app.begins();
    allow(0o700);
    assert!(!goes_on);
    assert_eq!(app.titles().len(), 1);
    assert!(!app.is_needless(), "the day is not done");
}

#[test]
fn it_leaves_a_question_to_the_window() {
    let app = App::new(IN_40_DAYS, Renew::Away);
    let note = app_folder(&app.pc.fake).join("switch.json");
    fs::write(&note, "{").unwrap();
    app.goes_away();
    let starts = app.pc.starts();
    assert!(!app.is_needless());
    assert!(!app.begins());
    assert!(note.exists());
    assert_eq!(app.pc.starts(), starts);
    assert!(!app.is_needless(), "the day is not done");

    // A damaged list is told in the window, and a reading would hide it.
    let list = app_folder(&app.pc.fake).join("accounts.json");
    fs::write(&list, "{").unwrap();
    let _ = fs::remove_file(app_folder(&app.pc.fake).join("accounts.json.last"));
    assert_eq!(app.is_needless(), app.pc.jobs.accounts.is_lost().unwrap());
}

#[test]
fn a_file_that_cannot_be_used_ends_the_check() {
    let app = App::new(IN_12_DAYS, Renew::Away);
    let file = app_folder(&app.pc.fake).join("renew.json");
    let _ = fs::remove_file(&file);
    fs::create_dir_all(&file).unwrap();
    app.goes_away();
    let starts = app.pc.starts();
    assert!(app.begins());
    let looks = (0..60).take_while(|_| app.looks()).count();
    assert_eq!(looks, 8);
    assert_eq!(app.titles(), [""; 0]);
    assert_eq!(app.pc.starts(), starts);
}

/// Does what the window does until the job has ended, and returns its line.
fn note_after(desk: &mut Desk, reports: &mpsc::Receiver<Report>) -> String {
    assert!(desk.working());
    while desk.working() {
        desk.report(reports.recv_timeout(Duration::from_secs(60)).unwrap());
    }
    desk.note.clone().unwrap()
}

#[test]
fn both_buttons_renew_and_go_back() {
    let app = App::new(IN_12_DAYS, Renew::Off);
    assert!(!app.begins());
    let code = app.code();
    let App {
        real, pc, windows, ..
    } = app;
    let ends = || {
        let accounts = pc.jobs.accounts.read().unwrap();
        accounts.find("Steam", COYOTE).unwrap().ends
    };
    let (sender, reports) = mpsc::channel();
    let mut desk = Desk::new(Arc::new(real), sender, || {});
    let before = ends();

    // The button of the notification.
    desk.renew_by_link(&code);
    let note = note_after(&mut desk, &reports);
    assert_eq!(note, "1 login renewed. It lasts until 20 July 2027.");
    assert_ne!(ends(), before);
    assert_eq!(pc.selected(), "grizzly");
    assert!(pc.is_open());
    let starts = pc.starts();
    desk.renew_by_link(&code);
    assert!(!desk.working(), "it was used before");

    // The button of the window, with nothing to renew and then with a login that Steam refuses.
    desk.renew();
    assert!(!desk.working());
    assert_eq!(pc.starts(), starts);
    pc.pass(200 * DAY);
    lock(&pc.plan).refused.insert("coyote");
    desk.renew();
    let note = note_after(&mut desk, &reports);
    assert!(note.contains(" needs a new sign-in."), "{note}");
    assert_eq!(pc.selected(), "grizzly");
    // Every job can change the accounts, so the daily task was looked at after the first one.
    assert_eq!(windows.0.lock().unwrap().tasks, [true]);
}

/// Windows must not start the app of a new user before they have asked for it.
#[test]
fn a_new_folder_has_no_task_until_the_user_turns_something_on() {
    let pc = Pc::new();
    assert!(pc.jobs.settings.read().unwrap() == raswitcher_core::settings::Settings::default());
    let app = App::start(pc);
    let steam = app.real.content().launcher("Steam").unwrap().clone();
    assert!(!steam.accounts.is_empty());
    let task = || {
        app.real.sync_daily_task();
        *app.asked().tasks.last().unwrap()
    };
    assert!(!task());
    let settings = app.real.content().settings.unwrap();
    for (warn, renew, wanted) in [
        (true, Renewal::Off, true),
        (false, Renewal::Off, false),
        (false, Renewal::Away, true),
        (true, Renewal::Away, true),
        (false, Renewal::Off, false),
    ] {
        let settings = Settings {
            warn,
            renew,
            ..settings
        };
        app.real.save_settings(settings).unwrap();
        assert_eq!(task(), wanted, "{warn} {renew:?}");
    }
}

#[test]
fn a_check_that_was_ended_goes_on_at_the_next_start() {
    let App { real, pc, .. } = App::new(IN_40_DAYS, Renew::Away);
    let (sender, reports) = mpsc::channel();
    let mut desk = Desk::new(Arc::new(real), sender, || {});
    desk.begin_check();
    while desk.looking() {
        desk.report(reports.recv_timeout(Duration::from_secs(60)).unwrap());
    }
    assert!(!desk.check_is_over(), "it waits until the user is away");
    desk.quit();
    assert!(desk.is_over());
    pc.pass(4 * HOUR);
    let app = App::start(pc);
    assert!(!app.is_needless());
    app.goes_away();
    assert!(!app.begins());
    assert_eq!(app.days_of_coyote(), Some(210));
}

#[test]
fn the_task_follows_the_settings_and_the_accounts() {
    let app = App::new(IN_40_DAYS, Renew::Off);
    let save = |warn| {
        let settings = Settings {
            warn,
            ..app.real.content().settings.unwrap()
        };
        app.real.save_settings(settings).unwrap();
        app.real.sync_daily_task();
    };
    // An account that was removed does not count, and does not hide the others.
    let remove = |id: &str| {
        let now = app.pc.fake.now();
        let remove = |accounts: &mut Accounts| {
            let mut all = accounts.of_mut("Steam").iter_mut();
            all.find(|a| a.id == id).unwrap().removed_at = Some(now);
        };
        app.pc.jobs.accounts.change(remove).unwrap();
    };
    remove(COYOTE);
    app.real.sync_daily_task();
    save(true);
    assert_eq!(app.asked().tasks, [true]);
    save(false);
    save(false);
    assert_eq!(app.asked().tasks, [true, false]);

    // The check removes a task that is not needed any more.
    assert!(!app.begins());
    assert_eq!(app.asked().tasks, [true, false, false]);
    save(true);
    assert_eq!(app.asked().tasks.last(), Some(&true));
}

#[test]
fn the_example_only_opens_the_window() {
    let app = App::new(IN_12_DAYS, Renew::Off);
    app.real.read_again();
    app.real.show_example();
    let (title, _, action) = app.asked().toasts[0].clone();
    assert!(title.ends_with(": 12 days left"), "{title}");
    assert_eq!(action.as_deref(), Some("only opens: Renew now"));
    // It is no warning, so the real one still comes.
    assert!(!app.begins());
    assert_eq!(app.titles().len(), 2);

    // Without a due login, it shows the next one as it will look.
    let app = App::new(IN_40_DAYS, Renew::Off);
    app.real.read_again();
    app.real.show_example();
    assert!(app.titles()[0].ends_with(": 20 days left"));
}

#[test]
fn a_copy_without_windows_does_nothing() {
    let app = App::new(IN_12_DAYS, Renew::Away);
    let make = |_: &Arc<dyn System>, _: &Jobs, _: &_| vec![];
    let real = Real::new(app.pc.fake.clone(), Box::new(make), PathBuf::new()).unwrap();
    assert!(!real.check_logins(true, &|| false));
    real.sync_daily_task();
}

#[cfg(feature = "demo")]
#[test]
fn a_test_build_can_make_a_login_due() {
    let app = App::new(IN_40_DAYS, Renew::Off);
    app.pc.fake.set_variable("RASWITCHER_DAYS", "25");
    assert!(!app.begins());
    assert!(app.titles()[0].ends_with(": 15 days left"));
}
