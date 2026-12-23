//! All launchers of `core` in the window, on a made-up PC.

use std::{fs, path::PathBuf, sync::Arc};

use raswitcher::{
    os::launchers,
    real::{self, Real},
    worker::{Backend, KnownAccount},
};
use raswitcher_core::{
    error::{Error, Problem},
    launcher::KEYS,
    microsoft::{STORE_APP, XBOX_APP},
    os::{Folder, Folders, Hive, Key, Registry, System, Value, fake::Fake},
};

const ADDRESSES: &str = r"Software\Microsoft\IdentityCRL\UserExtendedProperties";
const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\Store";
const GAMING: &str = r"Software\Microsoft\GamingServicesAuth";
const GRIZZLY: &str = "00AA00000000000A";
const COYOTE: &str = "00AA00000000000B";

struct Pc {
    fake: Arc<Fake>,
    _folder: tempfile::TempDir,
}

impl Pc {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::new(folder.path()));
        Self {
            fake,
            _folder: folder,
        }
    }

    /// The Xbox app and the Store are signed in to grizzly, and Windows knows coyote as well.
    fn with_microsoft() -> Self {
        let pc = Self::new();
        for app in [XBOX_APP, STORE_APP] {
            let folder = pc.fake.folder(Folder::ProgramFiles).unwrap().join(app);
            fs::create_dir_all(&folder).unwrap();
            pc.fake.install_package(app, folder);
        }
        for (name, id) in [("grizzly", GRIZZLY), ("coyote", COYOTE)] {
            pc.set(&format!(r"{ADDRESSES}\{name}@example.com"), "puid", id);
        }
        pc.set(STORE, "PrimaryWebAccountId", GRIZZLY);
        pc.set(GAMING, "AccountIdV1", GRIZZLY);
        let xuid = Value::Qword(1001);
        let gaming = Key::new(Hive::CurrentUser, GAMING);
        pc.fake.set_value(&gaming, "Xuid", &xuid).unwrap();
        pc
    }

    fn set(&self, key: &str, name: &str, text: &str) {
        let key = Key::new(Hive::CurrentUser, key);
        self.fake
            .set_value(&key, name, &Value::Text(text.into()))
            .unwrap();
    }

    fn system(&self) -> Arc<dyn System> {
        self.fake.clone()
    }

    fn app(&self) -> Real {
        let program = PathBuf::from("raswitcher.exe");
        Real::new(self.system(), Box::new(launchers), program).unwrap()
    }
}

fn names(app: &Real, launcher: &str) -> Vec<String> {
    let content = app.content();
    let launcher = content.launcher(launcher).unwrap();
    launcher.accounts.iter().map(|a| a.id.clone()).collect()
}

#[test]
fn every_launcher_is_made_and_steam_comes_first() {
    let system = Pc::new().system();
    let jobs = real::jobs(&system).unwrap();
    let made = launchers(&system, &jobs, &jobs.settings.read().unwrap());
    let made: Vec<_> = made.iter().map(|launcher| launcher.key()).collect();
    assert_eq!(made[0], "Steam");
    assert_eq!(made[28..], ["Xbox", "Microsoft Store"]);
    let (mut made, mut all) = (made.clone(), KEYS.to_vec());
    made.sort_unstable();
    all.sort_unstable();
    assert_eq!(made, all);
}

/// Then the user can still open the page that names the program of a launcher.
#[test]
fn a_pc_without_any_launcher_shows_steam() {
    let app = Pc::new().app();
    let content = app.content();
    assert_eq!(content.launchers.len(), 1);
    assert_eq!(content.launchers[0].id, "Steam");
    assert_eq!(content.all_launchers.len(), KEYS.len());
    assert!(content.all_launchers.iter().all(|launcher| !launcher.found));
}

#[test]
fn an_account_that_windows_knows_is_added_to_the_store_alone() {
    let pc = Pc::with_microsoft();
    let app = pc.app();
    let known = |name: &str, id: &str, here| KnownAccount {
        id: id.into(),
        mail: format!("{name}@example.com"),
        here,
    };
    let mut listed = app.known_microsoft_accounts().unwrap();
    listed.sort_by(|a, b| a.id.cmp(&b.id));
    // The Store is signed in to grizzly, so that account is in the window already.
    assert_eq!(
        listed,
        [
            known("grizzly", GRIZZLY, true),
            known("coyote", COYOTE, false)
        ]
    );

    let before = (pc.fake.registry(), names(&app, "Xbox"));
    assert_eq!(app.add_microsoft_account(COYOTE).unwrap(), COYOTE);
    assert_eq!(names(&app, "Microsoft Store"), [GRIZZLY, COYOTE]);
    assert!(
        app.known_microsoft_accounts()
            .unwrap()
            .iter()
            .all(|known| known.here)
    );
    // Nothing was switched, and the Xbox app has its account as before.
    assert_eq!((pc.fake.registry(), names(&app, "Xbox")), before);
    assert_eq!(names(&pc.app(), "Microsoft Store"), [GRIZZLY, COYOTE]);

    let error = app.add_microsoft_account("00AA00000000000F").unwrap_err();
    assert!(matches!(
        error,
        Error::Problem(Problem::AccountUnknownToWindows)
    ));
}
