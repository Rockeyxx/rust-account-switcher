//! A PC with made-up launchers at the places of the real ones, and the program itself.

use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use raswitcher::{
    os::{autostart, launchers, remove_daily_task, system, task::task_name},
    real::Real,
    views::LauncherEntry,
    worker::Backend,
};
use raswitcher_core::{
    APP_NAME,
    jobs::{Jobs, Request, Task},
    launcher::{Progress, Step},
    os::{
        Close, CloseMethod, Folder, Folders, Hive, Key, Programs, Registry, Session, Start, System,
        Value, windows::Windows,
    },
};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            TaskScheduler::{ITaskService, TaskScheduler},
            Variant::VARIANT,
        },
    },
    core::{BSTR, Result},
};

use super::screen::{self, within};

/// The launchers of this PC that the first start shows, in the order of the window. The two of Epic
/// have the same name in Windows and the same program.
pub const SHOWN: [&str; 4] = [STEAM, "Epic Games", "Epic Games (Legacy)", SWITCHED];
/// These are there as well, but the user has to turn them on.
pub const HIDDEN: [&str; 3] = ["Discord", "Discord Canary", "Discord PTB"];
const STEAM: &str = "Steam";
/// Its login is one file, and it closes when it is asked to.
const SWITCHED: &str = "Escape from Tarkov";
const PROGRAM: &str = "BsgLauncher.exe";

const PATIENCE: Duration = Duration::from_secs(20);

pub fn program() -> &'static Path {
    static PROGRAM: LazyLock<PathBuf> = LazyLock::new(|| {
        // The sandbox sees the program at another place than the compiler.
        let now = std::env::var_os("CARGO_BIN_EXE_raswitcher");
        now.map_or(env!("CARGO_BIN_EXE_raswitcher").into(), PathBuf::from)
    });
    &PROGRAM
}

/// The newest build of the example. Cargo has more than one place for it.
fn dummy_launcher() -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let builds = tests.ancestors().take(7).flat_map(|folder| {
        let core = folder.join("raswitcher-core");
        let builds = core.read_dir().into_iter().flatten().flatten();
        let builds = builds.map(|build| build.path().join("out"));
        builds.chain([folder.join("examples")]).collect::<Vec<_>>()
    });
    let builds = builds.map(|folder| folder.join("dummy_launcher.exe"));
    let newest = builds
        .filter_map(|file| Some((fs::metadata(&file).ok()?.modified().ok()?, file)))
        .max();
    let (_, file) = newest.expect("build it first: cargo build --example dummy_launcher");
    file
}

fn folder(folder: Folder) -> PathBuf {
    Windows.folder(folder).unwrap()
}

fn steam_key() -> Key {
    Key::new(Hive::CurrentUser, r"Software\Valve\Steam")
}

/// The start entry of an installed RASwitcher.
fn has_start_entry() -> bool {
    let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let entry = Windows.value(&Key::new(Hive::CurrentUser, run), APP_NAME);
    entry.unwrap().is_some()
}

/// Whether Windows has the daily task of this user.
pub fn has_daily_task() -> bool {
    let name = task_name(&Windows.user_id().unwrap()).unwrap();
    let empty = VARIANT::default();
    // SAFETY: COM is started before it is used, and all arguments live until the calls return.
    let task = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let tasks: Result<ITaskService> =
            CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER);
        let tasks = tasks.unwrap();
        tasks.Connect(&empty, &empty, &empty, &empty).unwrap();
        let folder = tasks.GetFolder(&BSTR::from(r"\")).unwrap();
        folder.GetTask(&BSTR::from(name))
    };
    match task {
        Ok(_) => true,
        Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => false,
        Err(error) => panic!("{error}"),
    }
}

/// The programs that this test starts and ends by their names.
fn any_runs(names: &[&str]) -> bool {
    let programs = Windows.programs().unwrap();
    let mut names = names.iter();
    names.any(|name| programs.iter().any(|p| p.name.eq_ignore_ascii_case(name)))
}

/// Dropping it removes everything again.
pub struct Pc {
    system: Arc<dyn System>,
    jobs: Jobs,
    /// The program of the launcher that is switched, and the file with its login.
    launcher: PathBuf,
    login: PathBuf,
    made: Vec<PathBuf>,
}

impl Pc {
    pub fn new() -> Self {
        let (local, roaming) = (folder(Folder::Local), folder(Folder::Roaming));
        let programs = folder(Folder::ProgramFilesX86);
        let menu = roaming.join(r"Microsoft\Windows\Start Menu\Programs\RASwitcher-test");
        let steam = PathBuf::from(r"C:\RASwitcher-test");
        let tarkov = PathBuf::from(r"C:\Battlestate Games");
        let places = [
            steam.join("steam.exe"),
            local.join(r"Discord\Update.exe"),
            local.join(r"DiscordCanary\Update.exe"),
            local.join(r"DiscordPTB\Update.exe"),
            local.join(r"Epic Games\Launcher\EpicGamesLauncher.exe"),
            programs.join(r"Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe"),
            tarkov.join("BsgLauncher").join(PROGRAM),
        ];
        let made = vec![
            steam.clone(),
            local.join("Discord"),
            local.join("DiscordCanary"),
            local.join("DiscordPTB"),
            local.join("Epic Games"),
            programs.join("Epic Games"),
            tarkov.clone(),
            roaming.join("Battlestate Games"),
            local.join("RASwitcher"),
            menu.clone(),
        ];
        let is_new = made.iter().all(|folder| !folder.exists())
            && Windows.values(&steam_key()).unwrap().is_none()
            && !has_start_entry()
            && !has_daily_task()
            && !any_runs(&["raswitcher.exe", "steam.exe", PROGRAM]);
        assert!(
            is_new,
            "this PC has real launchers or RASwitcher, so nothing was changed"
        );
        let dummy = dummy_launcher();
        let system = system().unwrap();
        let pc = Self {
            jobs: Jobs::new(local.join("RASwitcher"), Arc::clone(&system)),
            system,
            launcher: places[6].clone(),
            login: roaming.join(r"Battlestate Games\BsgLauncher\settings"),
            made,
        };
        for place in &places {
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::copy(&dummy, place).unwrap();
        }
        // The app does not know the options of the dummy launcher.
        fs::write(pc.launcher.with_extension("args"), "--window\ntest").unwrap();
        // As many shortcuts as on a PC with a lot of programs. Each launcher that is not at its usual
        // place is looked for in all of them.
        for number in 0..300 {
            let folder = menu.join(format!("Folder {}", number / 5));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("Program {number}.lnk")), "").unwrap();
        }
        fs::create_dir(steam.join("config")).unwrap();
        fs::write(
            steam.join(r"config\loginusers.vdf"),
            "\"users\"\n{\n\t\"76561197960265729\"\n\t{\n\t\t\"AccountName\"\t\t\"bulldog\"\n\
             \t\t\"PersonaName\"\t\t\"Bulldog\"\n\t\t\"RememberPassword\"\t\t\"1\"\n\
             \t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"1790000000\"\n\t}\n}\n",
        )
        .unwrap();
        let path = Value::Text("c:/raswitcher-test".into());
        Windows.set_value(&steam_key(), "SteamPath", &path).unwrap();
        pc
    }

    /// As the switch in Settings does it.
    pub fn turn_warning_on(&self) {
        self.jobs.settings.change(|s| s.warn = true).unwrap();
    }

    /// Signs in to coyote and then to grizzly, as the page Add does it.
    pub fn add_two_accounts(&self) {
        self.sign_in("coyote");
        let settings = self.jobs.settings.read().unwrap();
        let mut launchers = launchers(&self.system, &self.jobs, &settings);
        let add = Request::new(Task::Add {
            launcher: SWITCHED.into(),
        });
        let added = self.jobs.run(&mut launchers, &add, self);
        added.map_err(|stopped| stopped.error).unwrap();
        let settings = &self.jobs.settings;
        settings
            .change(|settings| settings.last_launcher = Some(SWITCHED.into()))
            .unwrap();
    }

    fn sign_in(&self, name: &str) {
        fs::create_dir_all(self.login.parent().unwrap()).unwrap();
        let login = format!(r#"{{"login":"{name}@example.com","saveLogin":true}}"#);
        fs::write(&self.login, login).unwrap();
    }

    /// The name in the launcher's own file, or nothing while it is written.
    pub fn signed_in(&self) -> String {
        let login = fs::read_to_string(&self.login).unwrap_or_default();
        let name = login.split('"').nth(3).unwrap_or_default();
        name.trim_end_matches("@example.com").into()
    }

    /// Nobody can change the file with the login until this is dropped.
    pub fn lock_login(&self) -> File {
        const FILE_SHARE_READ: u32 = 1;
        let mut options = File::options();
        options.read(true).share_mode(FILE_SHARE_READ);
        options.open(&self.login).unwrap()
    }

    pub fn delete_login(&self) {
        fs::remove_file(&self.login).unwrap();
    }

    pub fn open_launcher(&self) {
        let program = self.launcher.clone();
        let start = Start {
            program,
            args: vec![],
            hidden: false,
        };
        Windows.start(&start).unwrap();
        assert!(within(PATIENCE, || self.launcher_runs()));
    }

    pub fn launcher_runs(&self) -> bool {
        any_runs(&[PROGRAM])
    }

    /// The confirmed switches to this account.
    pub fn uses(&self, name: &str) -> u32 {
        let accounts = self.jobs.accounts.read().unwrap();
        let id = format!("{name}@example.com");
        accounts
            .find(SWITCHED, &id)
            .map_or(0, |account| account.uses)
    }

    /// Whether there is a note about a job that has not ended.
    pub fn has_note(&self) -> bool {
        self.jobs.folder().join("switch.json").exists()
    }

    /// The launchers that the app shows, and the hidden ones that it has found. It reads what the
    /// running copy has saved.
    pub fn found(&self) -> (Vec<String>, Vec<String>) {
        let mut all = self.app().content().all_launchers;
        // The PC itself can have these two of Windows.
        all.retain(|l| l.found && !["Xbox", "Microsoft Store"].contains(&&*l.id));
        let (shown, hidden): (Vec<_>, Vec<_>) = all.into_iter().partition(|l| l.shown);
        let ids = |all: Vec<LauncherEntry>| all.into_iter().map(|l| l.id).collect();
        (ids(shown), ids(hidden))
    }

    fn app(&self) -> Real {
        let system = Arc::clone(&self.system);
        Real::new(system, Box::new(launchers), program().into()).unwrap()
    }

    pub fn looked_for_update(&self) -> bool {
        let settings = self.jobs.settings.read().unwrap();
        settings.last_update_check.is_some()
    }

    pub fn log(&self) -> String {
        let file = self.jobs.folder().join(r"Logs\raswitcher.log");
        fs::read_to_string(file).unwrap_or_default()
    }

    /// How long the app needs to look for all launchers and to read the shown ones, as it does when
    /// the user comes back to its window.
    pub fn reading(&self) -> Duration {
        let app = self.app();
        let begin = Instant::now();
        app.read_again();
        begin.elapsed()
    }
}

/// The user of the page Add, who signs in to grizzly and says so.
impl Progress for Pc {
    fn step(&self, step: Step) {
        if step == Step::WaitingForSignIn {
            self.sign_in("grizzly");
        }
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn says_signed_in(&self) -> bool {
        true
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = Windows.close(&Close {
            names: vec![PROGRAM.into()],
            folder: PathBuf::new(),
            method: CloseMethod::End,
        });
        let _ = Windows.delete_key(&steam_key());
        let _ = autostart::start_with_windows(&Windows, program(), false);
        let _ = remove_daily_task();
        for folder in &self.made {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// A running copy of the app.
pub struct Copy(Child);

impl Copy {
    pub fn start(options: &[&str]) -> Self {
        Self(Command::new(program()).args(options).spawn().unwrap())
    }

    /// Waits for its window.
    pub fn window(&mut self) -> HWND {
        let begin = Instant::now();
        let mut window = None;
        within(PATIENCE, || {
            window = screen::window_of(self.0.id());
            window.is_some()
        });
        println!("the window was there after {:?}", begin.elapsed());
        window.unwrap_or_else(|| panic!("no window, the app: {:?}", self.0.try_wait()))
    }

    pub fn has_window(&self) -> bool {
        screen::window_of(self.0.id()).is_some()
    }

    pub fn runs(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// Waits until it has ended by itself.
    pub fn ends_well(&mut self) -> bool {
        within(PATIENCE, || !self.runs()) && self.0.wait().unwrap().success()
    }

    pub fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
