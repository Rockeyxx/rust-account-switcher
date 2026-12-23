//! The page "Import from TcNo" with the real backend and all launchers, on a made-up PC.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::Duration,
};

use raswitcher::{
    desk::{Asking, Desk, Mode},
    os::launchers,
    pictures::Picture,
    real::Real,
    texts,
    ui::Page,
    worker::{Backend, Report, TcnoState},
};
use raswitcher_core::{
    error::Problem,
    import,
    os::{Folder, Folders, fake::Fake},
    steam::root,
};

const OBS: &str = "OBS Studio";
const ID_FILE: &str = "TcNoAccSwitcher-ID.instance";
const SECURITY: &str = "Security/security.json";

struct App {
    fake: Arc<Fake>,
    real: Arc<Real>,
    desk: Desk,
    reports: mpsc::Receiver<Report>,
    /// TcNo's folder.
    tcno: PathBuf,
    folder: tempfile::TempDir,
}

impl App {
    /// OBS Studio is on this PC. The app does not show it by itself, as TcNo does. TcNo has two
    /// accounts of it, one without a login, and one of a launcher that is not on this PC.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::new(folder.path()));
        let roaming = fake.folder(Folder::Roaming).unwrap();
        for name in ["AppData", "XDG_CONFIG_HOME"] {
            fake.set_variable(name, roaming.to_str().unwrap());
        }
        let tcno = PathBuf::from(import::usual_folder(&*fake).unwrap());
        let app = Self::with_tcno_in(folder, fake, tcno);
        for (id, name) in [("a", "Nova"), ("b", "Lynx")] {
            app.save_login(OBS, name, id);
        }
        app.write(&format!("LoginCache/{OBS}/Puma/{ID_FILE}"), "c");
        app.write(
            &format!("LoginCache/{OBS}/ids.json"),
            r#"{"ids": {"a": "Nova", "b": "Lynx", "c": "Puma"},
                "lastused": {"a": "2026-12-21T18:30:00Z", "b": "yesterday"}}"#,
        );
        app.write(
            &format!("LoginCache/{OBS}/order.json"),
            r#"["b", "a", "c"]"#,
        );
        app.write("LoginCache/Jagex/Tiger/settings.json", "{}");
        app.write("LoginCache/Jagex/ids.json", r#"{"d": "Tiger"}"#);
        app
    }

    fn with_tcno_in(folder: tempfile::TempDir, fake: Arc<Fake>, tcno: PathBuf) -> Self {
        let programs = fake.folder(Folder::ProgramFiles).unwrap();
        let obs = programs.join("obs-studio/bin/64bit/obs64.exe");
        fs::create_dir_all(obs.parent().unwrap()).unwrap();
        fs::write(obs, "").unwrap();
        let (real, desk, reports) = start(&fake);
        Self {
            fake,
            real,
            desk,
            reports,
            tcno,
            folder,
        }
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let file = self.tcno.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn save_login(&self, launcher: &str, name: &str, id: &str) {
        for (file, text) in [
            ("global.ini", name),
            ("basic/scenes.json", name),
            (ID_FILE, id),
        ] {
            self.write(&format!("LoginCache/{launcher}/{name}/{file}"), text);
        }
    }

    /// Every file in TcNo's folder with its content and time.
    fn tcno_files(&self) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.tcno.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let time = path.metadata().unwrap().modified().unwrap();
                    found.insert(path.clone(), (fs::read(&path).unwrap(), time));
                }
            }
        }
        found
    }

    fn rows(&self) -> Vec<(&str, &str, TcnoState)> {
        let rows = self.desk.import_accounts.iter();
        rows.map(|a| (a.name.as_str(), a.used.as_str(), a.state))
            .collect()
    }

    /// The accounts of OBS Studio in the window, if the window shows it.
    fn names(&self) -> Option<Vec<&str>> {
        let accounts = self.desk.content.launcher(OBS)?.accounts.iter();
        Some(accounts.map(|account| account.shown_name()).collect())
    }

    /// Runs the import to its end, and says which accounts the display has shown.
    fn import(&mut self) -> Vec<String> {
        self.desk.run_import();
        let mut shown = Vec::new();
        while let Mode::Working(_) = &self.desk.mode {
            let report = self.reports.recv_timeout(Duration::from_secs(20));
            self.desk.report(report.expect("the import goes on"));
            if let Mode::Working(working) = &self.desk.mode {
                shown.extend(working.copying.map(|at| format!("{at} {}", working.lit)));
            }
        }
        shown
    }

    fn note(&self) -> &str {
        self.desk.note.as_deref().unwrap_or_default()
    }

    fn page_note(&self) -> &str {
        self.desk.page_note.as_deref().unwrap_or_default()
    }
}

fn start(fake: &Arc<Fake>) -> (Arc<Real>, Desk, mpsc::Receiver<Report>) {
    let program = PathBuf::from("raswitcher.exe");
    let real = Arc::new(Real::new(fake.clone(), Box::new(launchers), program).unwrap());
    let (sender, reports) = mpsc::channel();
    let mut desk = Desk::new(real.clone(), sender, || {});
    desk.begin();
    (real, desk, reports)
}

fn png() -> Vec<u8> {
    let mut file = std::io::Cursor::new(vec![]);
    let image = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255]));
    image.write_to(&mut file, image::ImageFormat::Png).unwrap();
    file.into_inner()
}

#[test]
fn the_chosen_accounts_come_and_tcno_stays_as_it_is() {
    let mut app = App::new();
    app.write("wwwroot/img/profiles/obs_studio/a.png", png());
    app.write("wwwroot/img/profiles/obs_studio/a.manual_profile", "");
    app.write("wwwroot/img/profiles/obs_studio/b.png", "no picture");
    app.write("wwwroot/img/profiles/obs_studio/b.manual_profile", "");
    let before = app.tcno_files();
    assert_eq!(app.names(), None);

    app.desk.open_import();
    assert_eq!(
        app.rows(),
        [
            ("Tiger", "", TcnoState::NoLauncher),
            ("Lynx", "", TcnoState::Ready),
            ("Nova", "Yesterday", TcnoState::Ready),
            ("Puma", "", TcnoState::NeedsSignIn),
        ]
    );
    assert!(!app.desk.import_needs_folder);
    assert_eq!(app.desk.import_selected_count(), 2);

    assert_eq!(app.import(), ["0 15", "1 30"]);
    assert_eq!(app.desk.page, Page::Accounts);
    assert_eq!(app.note(), "2 accounts copied from TcNo.");
    assert_eq!(app.desk.open_now(), OBS);
    assert_eq!(app.names().unwrap(), ["Lynx", "Nova"]);
    let accounts = &app.desk.content.launcher(OBS).unwrap().accounts;
    // A file that is no picture does not stop the import.
    assert!(accounts[0].own_picture.is_none());
    assert!(matches!(
        accounts[1].own_picture,
        Some(Picture::File { .. })
    ));

    app.desk.open_import();
    let states: Vec<_> = app.rows().into_iter().map(|row| row.2).collect();
    use TcnoState::{AlreadyHere, NeedsSignIn, NoLauncher};
    assert_eq!(states, [NoLauncher, AlreadyHere, AlreadyHere, NeedsSignIn]);
    assert_eq!(app.desk.import_selected_count(), 0);
    assert!(app.tcno_files() == before, "TcNo's folder has changed");
}

/// Version 4 leaves the pictures of the C# version in their folder, without a mark.
#[test]
fn pictures_of_the_older_version_come_too() {
    let mut app = App::new();
    app.write("wwwroot/img/profiles/OBS Studio/a.jpg", png());
    app.write("wwwroot/img/profiles/OBS Studio/b.jpg", "no picture");
    app.desk.open_import();
    app.import();
    assert_eq!(app.note(), "2 accounts copied from TcNo.");
    let accounts = &app.desk.content.launcher(OBS).unwrap().accounts;
    let own: Vec<_> = accounts.iter().map(|a| a.own_picture.is_some()).collect();
    assert_eq!(
        (app.names().unwrap(), own),
        (vec!["Lynx", "Nova"], vec![false, true])
    );
}

/// The first switch to such an account asks for the password, unless Steam still has its login.
#[test]
fn an_account_that_steam_has_lost_says_whether_it_needs_a_sign_in() {
    const ID: &str = "76561197960265729";
    let logins = |entry: &str| {
        let sections = [
            "MachineUserConfigStore",
            "Software",
            "Valve",
            "Steam",
            "ConnectCache",
        ];
        let text = sections.map(|name| format!("\"{name}\"\n{{\n")).concat();
        Some(format!("{text}{entry}{}", "}\n".repeat(sections.len())))
    };
    // The name of the entry is the CRC-32 of the login, here a known test value, and a 1.
    let entry = "\"cbf439261\" \"0a01\"\n";
    let expired = ("Expired", "Sign in to Grizzly");
    for (logins, shown) in [
        (logins(""), expired),
        (None, expired),
        (logins(entry), ("Unknown", "Switch to Grizzly")),
    ] {
        let mut app = App::new();
        let steam = app
            .fake
            .folder(Folder::ProgramFilesX86)
            .unwrap()
            .join("Steam");
        fs::create_dir_all(steam.join("config")).unwrap();
        fs::write(steam.join(root::program_name(&*app.fake)), "").unwrap();
        fs::write(root::login_users(&steam), "\"users\"\n{\n}\n").unwrap();
        if let Some(logins) = logins {
            let local = app.fake.folder(Folder::Local).unwrap().join("Steam");
            fs::create_dir_all(&local).unwrap();
            fs::write(local.join("local.vdf"), logins).unwrap();
        }
        app.write(
            "LoginCache/Steam/accounts.json",
            format!(
                r#"{{"version": 1, "entries": [{{"steamId64": "{ID}",
                    "accountName": "123456789", "personaName": "Grizzly"}}]}}"#
            ),
        );
        app.write(&format!("wwwroot/img/profiles/steam/{ID}.jpg"), png());

        app.desk.open_import();
        app.import();
        assert_eq!(app.note(), "3 accounts copied from TcNo.");
        let steam = app.desk.content.launcher("Steam").unwrap();
        let account = steam.account(ID).unwrap();
        let life = steam.life(account, app.real.clock().now());
        let button = texts::switch_to(account.shown_name(), life);
        assert_eq!((&*texts::days(life), &*button), shown);
        // Steam's own picture takes the place of this one after the first switch.
        assert!(account.picture.is_some() && account.own_picture.is_none());
    }
}

#[test]
fn the_page_shows_what_could_not_be_copied() {
    let mut app = App::new();
    app.desk.open_import();
    let login = app.tcno.join(format!("LoginCache/{OBS}/Lynx"));
    fs::remove_dir_all(&login).unwrap();
    app.import();
    assert_eq!(app.desk.page, Page::Import);
    assert_eq!(
        app.page_note(),
        "1 account copied from TcNo. 1 account could not be copied."
    );
    let lynx = (OBS.to_owned(), "b".to_owned());
    assert_eq!(app.desk.import_failed, [lynx]);
    assert_eq!(app.names().unwrap(), ["Nova"]);
    // Nova is here now, and Lynx can be tried again.
    assert_eq!(app.desk.import_selected_count(), 1);
    app.import();
    assert_eq!(app.page_note(), "1 account could not be copied.");

    app.save_login(OBS, "Lynx", "b");
    app.import();
    assert_eq!(app.desk.page, Page::Accounts);
    assert_eq!(app.note(), "1 account copied from TcNo.");
    // In TcNo, Lynx stands before Nova. It was not copied then, so it comes after it.
    assert_eq!(app.names().unwrap(), ["Nova", "Lynx"]);
}

#[test]
fn encrypted_accounts_wait_until_the_user_has_turned_that_off() {
    let mut app = App::new();
    app.write(SECURITY, r#"{"savedAccountDataEncrypted": true}"#);
    app.desk.open_import();
    let encrypted = texts::tcno_problem(&Problem::TcnoEncrypted.into());
    assert_eq!(app.desk.import_error.as_deref(), Some(encrypted.as_str()));
    assert!(app.rows().is_empty() && !app.desk.import_needs_folder);

    app.write(SECURITY, r#"{"savedAccountDataEncrypted": false}"#);
    app.desk.open_import();
    assert_eq!(app.desk.import_error, None);
    // It is turned on again before the copy.
    app.write(SECURITY, r#"{"savedAccountDataEncrypted": true}"#);
    app.import();
    assert_eq!(app.desk.page, Page::Import);
    assert_eq!(app.desk.import_error.as_deref(), Some(encrypted.as_str()));
    assert_eq!(app.names(), None);

    app.write(SECURITY, r#"{"savedAccountDataEncrypted": false}"#);
    app.desk.open_import();
    fs::remove_dir_all(app.tcno.join(format!("LoginCache/{OBS}/Lynx"))).unwrap();
    app.import();
    let again = "You can turn on TcNo's encryption again.";
    let some = "1 account copied from TcNo. 1 account could not be copied.";
    assert_eq!(app.page_note(), format!("{some} {again}"));
    app.save_login(OBS, "Lynx", "b");
    app.import();
    assert_eq!(app.note(), format!("1 account copied from TcNo. {again}"));

    app.save_login(OBS, "Tiger", "e");
    app.write(
        &format!("LoginCache/{OBS}/ids.json"),
        r#"{"a": "Nova", "e": "Tiger"}"#,
    );
    app.desk.open_import();
    app.import();
    assert_eq!(app.note(), "1 account copied from TcNo.");
}

/// Another copy of the app can be faster.
#[test]
fn an_account_that_has_come_meanwhile_did_not_fail() {
    let mut app = App::new();
    app.desk.open_import();
    let (_real, mut desk, mut reports) = start(&app.fake);
    let mut change_copy = |app: &mut App| {
        std::mem::swap(&mut app.desk, &mut desk);
        std::mem::swap(&mut app.reports, &mut reports);
    };
    change_copy(&mut app);
    app.desk.open_import();
    app.desk.toggle_import(OBS, "b");
    app.import();
    assert_eq!(app.note(), "1 account copied from TcNo.");

    change_copy(&mut app);
    assert_eq!(app.desk.import_selected_count(), 2);
    app.import();
    assert_eq!(app.note(), "1 account copied from TcNo.");
    assert_eq!(app.names().unwrap(), ["Nova", "Lynx"]);

    app.save_login(OBS, "Tiger", "e");
    app.write(&format!("LoginCache/{OBS}/ids.json"), r#"{"e": "Tiger"}"#);
    app.desk.open_import();
    change_copy(&mut app);
    app.desk.open_import();
    app.import();
    change_copy(&mut app);
    assert_eq!(app.desk.import_selected_count(), 1);
    app.import();
    assert_eq!((app.desk.page, app.page_note()), (Page::Import, ""));
    assert!(app.desk.import_failed.is_empty());
    let tiger = app.rows().pop().unwrap();
    assert_eq!(tiger, ("Tiger", "", TcnoState::AlreadyHere));
}

#[test]
fn an_import_is_a_job_like_a_switch() {
    let mut app = App::new();
    app.desk.open_import();
    app.fake.set_job_elsewhere(true);
    app.import();
    let asks = |mode: &Mode| match mode {
        Mode::Asking(asking) => match &**asking {
            Asking::Stopped(trouble) => Some(trouble.problem.clone()),
            _ => None,
        },
        _ => None,
    };
    assert_eq!(asks(&app.desk.mode), Some(Problem::BusyForOtherUser));
    assert_eq!(app.names(), None);
    app.desk.no();
    assert_eq!(app.desk.page, Page::Import);
    app.fake.set_job_elsewhere(false);
    app.import();
    assert_eq!(app.names().unwrap().len(), 2);
}

/// TcNo without an installer has its data next to the program.
#[test]
fn the_user_can_name_the_folder_of_tcno() {
    let elsewhere = tempfile::tempdir().unwrap();
    let program = elsewhere.path().join("Tools");
    let data = program.join("TcNo Account Switcher");
    let folder = tempfile::tempdir().unwrap();
    let fake = Arc::new(Fake::new(folder.path()));
    let mut app = App::with_tcno_in(folder, fake, data.clone());
    app.desk.open_import();
    let missing = "TcNo was not found. Choose its folder.";
    assert_eq!(app.desk.import_error.as_deref(), Some(missing));
    assert!(app.desk.import_needs_folder);

    app.save_login(OBS, "Nova", "a");
    app.write(&format!("LoginCache/{OBS}/ids.json"), r#"{"a": "Nova"}"#);
    let wrong = app.real.use_tcno_folder(app.folder.path().into());
    app.desk.tcno_folder_chosen(wrong.map(|()| true));
    assert_eq!(app.desk.import_error.as_deref(), Some(missing));
    let login = data.join("LoginCache");
    for chosen in [&program, &data, &login] {
        let chosen: &Path = chosen;
        let used = app.real.use_tcno_folder(chosen.into());
        app.desk.tcno_folder_chosen(used.map(|()| true));
        assert_eq!(app.rows(), [("Nova", "", TcnoState::Ready)], "{chosen:?}");
        assert!(!app.desk.import_needs_folder);
    }
    app.import();
    assert_eq!(app.names().unwrap(), ["Nova"]);
}

/// Meta Horizon Link is the new name of Oculus, and the window shows only one of them.
#[test]
fn accounts_of_oculus_stay_in_tcno_if_its_successor_is_here() {
    let mut app = App::new();
    app.write("LoginCache/Oculus/ids.json", r#"{"o": "Grizzly"}"#);
    app.write("LoginCache/Oculus/Grizzly/OculusClient/Cookies", "c");
    let install = |program: &str| {
        let programs = app.fake.folder(Folder::ProgramFiles).unwrap();
        let program = programs.join(program);
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(program, "").unwrap();
    };
    let state = |desk: &mut Desk| {
        desk.open_import();
        let mut accounts = desk.import_accounts.iter();
        accounts.find(|a| a.name == "Grizzly").unwrap().state
    };
    install("Oculus/Support/oculus-client/OculusClient.exe");
    assert_ne!(state(&mut app.desk), TcnoState::NoLauncher);
    install("Meta Horizon/Support/oculus-client/Client.exe");
    assert_eq!(state(&mut app.desk), TcnoState::NoLauncher);
}

#[test]
fn a_damaged_list_is_named() {
    let mut app = App::new();
    app.write("LoginCache/Discord/ids.json", "{");
    app.desk.open_import();
    assert_eq!(app.desk.import_unreadable, ["Discord"]);
    assert_eq!(app.rows().len(), 4);
    assert_eq!(
        texts::tcno_unreadable(&app.desk.import_unreadable),
        "RASwitcher could not read TcNo's list of Discord."
    );
}
