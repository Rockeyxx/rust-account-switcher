//! A made-up Windows PC with the Xbox app and the Microsoft Store. Both behave as they did in the
//! tests of `docs/feasibility.md`:
//!
//! - `GamingServices` reads the Xbox profile only when it starts, and the Xbox app shows the profile
//!   that the service has read.
//! - The Xbox app signs itself out if the account of the Store changes while it or the service runs.
//!   It does the same at its next start if the profile was not written again after such a change.
//!   Then Windows forgets the profile completely.
//!
//! What Windows and the user do does not count as a call of the app.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use raswitcher_core::launcher::{Progress, Step};
use raswitcher_core::microsoft::{STORE_APP, XBOX_APP};
use raswitcher_core::os::fake::{Changed, Fake};
use raswitcher_core::os::{
    Folder, Folders, Hive, Key, Packages, Programs, Registry, ServiceState, Services, Value,
};

pub const SERVICE: &str = "GamingServices";
pub const GAMING_AUTH: &str = r"Software\Microsoft\GamingServicesAuth";
pub const XBOX_LIVE: &str = r"Software\Microsoft\XboxLive";
pub const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\Store";
pub const ADDRESSES: &str = r"Software\Microsoft\IdentityCRL\UserExtendedProperties";
const SECOND: Duration = Duration::from_secs(1);

pub struct User {
    pub name: &'static str,
    pub puid: &'static str,
    pub xuid: u64,
    /// Windows writes the ID in small letters here.
    pub addresses: &'static [&'static str],
}

pub const GRIZZLY: User = User {
    name: "Grizzly",
    puid: "00AA00000000000A",
    xuid: 1001,
    addresses: &["a.grizzly@example.com", "grizzly@example.com"],
};
pub const COYOTE: User = User {
    name: "Coyote",
    puid: "00AA00000000000B",
    xuid: 1002,
    addresses: &["coyote@example.com"],
};
pub const JELLYFISH: User = User {
    name: "Jellyfish",
    puid: "00AA00000000000C",
    xuid: 1003,
    addresses: &["jellyfish@example.com"],
};
pub const USERS: [&User; 3] = [&GRIZZLY, &COYOTE, &JELLYFISH];

pub fn key(path: &str) -> Key {
    Key::new(Hive::CurrentUser, path)
}

/// What Windows remembers besides the registry.
#[derive(Debug, Clone, Default)]
struct Memory {
    /// The Xuid that the service has read at its start.
    read: Option<u64>,
    /// The account of the Store as Windows has last seen it.
    store: Option<Value>,
    /// The Store has changed, and the Xbox profile was not written since.
    unprotected: bool,
    /// Windows does not accept the login of these accounts.
    refused: Vec<u64>,
}

pub struct Pc {
    pub fake: Arc<Fake>,
    root: tempfile::TempDir,
    memory: Mutex<Memory>,
    /// Windows or the user works at the moment, and not the app.
    pub not_the_app: AtomicBool,
    pub cancel: AtomicBool,
    pub steps: Mutex<Vec<Step>>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Pc {
    /// Grizzly is signed in to both, and Windows knows all accounts.
    pub fn new() -> Arc<Self> {
        let root = tempfile::tempdir().unwrap();
        let pc = Self::with(Fake::new(root.path()), root, Memory::default());
        for app in [XBOX_APP, STORE_APP] {
            let folder = pc.root.path().join("WindowsApps").join(app);
            fs::create_dir_all(&folder).unwrap();
            pc.fake.install_package(app, folder);
        }
        // Games have this file, and the Xbox app has it as well.
        let xbox = pc.fake.package_folder(XBOX_APP).unwrap();
        fs::write(xbox.join("MicrosoftGame.config"), "").unwrap();
        pc.fake.set_service(SERVICE, ServiceState::Running);
        for user in USERS {
            for address in user.addresses {
                let key = key(&format!(r"{ADDRESSES}\{address}"));
                pc.set(&key, "puid", Value::Text(user.puid.to_lowercase()));
            }
        }
        pc.set(&key(STORE), "Other", Value::Dword(7));
        pc.store_signs_in(&GRIZZLY);
        pc.xbox_signs_in(&GRIZZLY);
        pc
    }

    fn with(fake: Fake, root: tempfile::TempDir, memory: Memory) -> Arc<Self> {
        let pc = Arc::new(Self {
            fake: Arc::new(fake),
            root,
            memory: Mutex::new(memory),
            not_the_app: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            steps: Mutex::default(),
        });
        let react = |changed: Changed, step: fn(&Self)| {
            let pc_of_step = Arc::downgrade(&pc);
            pc.fake.on(changed, move |_| {
                if let Some(pc) = pc_of_step.upgrade() {
                    pc.by_itself(|| step(&pc));
                }
            });
        };
        react(
            Changed::Value("PrimaryWebAccountId".into()),
            Self::store_changed,
        );
        react(Changed::Value("Xuid".into()), Self::profile_written);
        react(Changed::ServiceStarted(SERVICE.into()), Self::service_reads);
        react(Changed::PackageOpened(XBOX_APP.into()), Self::xbox_opened);
        pc
    }

    /// The same PC with its files, as if the app had been ended at this moment.
    pub fn copied(&self) -> Arc<Self> {
        let root = tempfile::tempdir().unwrap();
        copy_folder(self.root.path(), root.path());
        let fake = self.fake.copy_to(root.path());
        Self::with(fake, root, lock(&self.memory).clone())
    }

    pub fn app_folder(&self) -> PathBuf {
        self.fake.folder(Folder::Local).unwrap().join("RASwitcher")
    }

    pub fn note(&self) -> bool {
        self.app_folder().join("switch.json").exists()
    }

    /// For what Windows or the user does.
    pub fn by_itself(&self, act: impl FnOnce()) {
        let before = self.not_the_app.swap(true, Ordering::SeqCst);
        act();
        self.not_the_app.store(before, Ordering::SeqCst);
    }

    pub fn set(&self, key: &Key, name: &str, value: Value) {
        self.by_itself(|| self.fake.set_value(key, name, &value).unwrap());
    }

    fn delete(&self, path: &str, name: &str) {
        self.by_itself(|| self.fake.delete_value(&key(path), name).unwrap());
    }

    fn get(&self, path: &str, name: &str) -> Option<Value> {
        self.fake.value(&key(path), name).unwrap()
    }

    pub fn after(self: &Arc<Self>, seconds: u64, act: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let pc = Arc::downgrade(self);
        self.fake
            .after(u32::try_from(seconds).unwrap() * SECOND, move |_| {
                if let Some(pc) = pc.upgrade() {
                    pc.by_itself(|| act(&pc));
                }
            });
    }

    // What Windows does

    fn store_changed(&self) {
        let now = self.get(STORE, "PrimaryWebAccountId");
        let before = std::mem::replace(&mut lock(&self.memory).store, now.clone());
        if now == before {
            return;
        }
        let stopped = self.fake.service(SERVICE).unwrap() == ServiceState::Stopped;
        if self.is_open(XBOX_APP) || !stopped {
            self.xbox_signs_out();
        } else {
            lock(&self.memory).unprotected = true;
        }
    }

    fn profile_written(&self) {
        let stopped = self.fake.service(SERVICE).unwrap() == ServiceState::Stopped;
        if stopped && !self.is_open(XBOX_APP) && self.profile().is_some() {
            lock(&self.memory).unprotected = false;
        }
    }

    fn service_reads(&self) {
        lock(&self.memory).read = self.profile().map(|(xuid, _)| xuid);
    }

    fn xbox_opened(&self) {
        if self.fake.service(SERVICE).unwrap() == ServiceState::Stopped {
            self.fake.set_service(SERVICE, ServiceState::Running);
            self.service_reads();
        }
        let memory = lock(&self.memory).clone();
        let refused = memory
            .read
            .is_some_and(|xuid| memory.refused.contains(&xuid));
        if memory.unprotected || refused {
            self.xbox_signs_out();
        } else {
            self.show_profile(memory.read);
        }
    }

    fn show_profile(&self, xuid: Option<u64>) {
        let Some(user) = USERS.iter().find(|user| Some(user.xuid) == xuid) else {
            return;
        };
        for (name, text) in [
            ("Xuid", user.xuid.to_string()),
            ("AccountId", user.puid.into()),
            ("UserName", user.addresses.last().unwrap().to_string()),
            ("Gamertag", user.name.into()),
        ] {
            self.set(&key(XBOX_LIVE), name, Value::Text(text));
        }
    }

    // What the user does

    pub fn open(&self, app: &str) {
        self.by_itself(|| self.fake.open_package(app).unwrap());
    }

    pub fn close(&self, app: &str) {
        self.fake
            .end(&format!("{}.exe", app.split('_').next().unwrap()));
    }

    pub fn store_signs_in(&self, user: &User) {
        let id = Value::Text(user.puid.into());
        self.set(&key(STORE), "PrimaryWebAccountId", id);
    }

    pub fn store_signs_out(&self) {
        self.delete(STORE, "PrimaryWebAccountId");
    }

    pub fn xbox_signs_in(&self, user: &User) {
        let auth = key(GAMING_AUTH);
        self.set(&auth, "AccountIdV1", Value::Text(user.puid.into()));
        self.set(&auth, "Xuid", Value::Qword(user.xuid));
        lock(&self.memory).unprotected = false;
        self.service_reads();
        self.show_profile(Some(user.xuid));
    }

    pub fn xbox_signs_out(&self) {
        for name in ["Xuid", "AccountIdV1"] {
            self.delete(GAMING_AUTH, name);
        }
        for name in ["Xuid", "AccountId", "UserName", "Gamertag"] {
            self.delete(XBOX_LIVE, name);
        }
        let mut memory = lock(&self.memory);
        memory.read = None;
        memory.unprotected = false;
    }

    pub fn refuse(&self, user: &User) {
        lock(&self.memory).refused.push(user.xuid);
    }

    // What a test looks at

    pub fn is_open(&self, app: &str) -> bool {
        let programs = self.fake.programs().unwrap();
        let mut packages = programs.iter().map(|p| self.fake.package_of(p.id));
        packages.any(|package| package.as_deref() == Some(app))
    }

    /// The two values, only if both are there.
    fn profile(&self) -> Option<(u64, String)> {
        let xuid = self.get(GAMING_AUTH, "Xuid");
        match (xuid, self.get(GAMING_AUTH, "AccountIdV1")) {
            (Some(Value::Qword(xuid)), Some(Value::Text(account))) => Some((xuid, account)),
            _ => None,
        }
    }

    /// Who is signed in to the Xbox app, in one word.
    pub fn xbox(&self) -> String {
        let (xuid, account) = match self.profile() {
            Some(profile) => profile,
            None if self.get(GAMING_AUTH, "AccountIdV1").is_some() => return "half".into(),
            None => return "nobody".into(),
        };
        let user = USERS.iter().find(|u| u.xuid == xuid && u.puid == account);
        user.map_or("a mix".into(), |user| user.name.into())
    }

    /// Who would be signed in after the user opens the Xbox app.
    pub fn xbox_after_opening(&self) -> String {
        let pc = self.copied();
        pc.close(XBOX_APP);
        pc.open(XBOX_APP);
        let shown = pc.get(XBOX_LIVE, "Gamertag");
        match (pc.xbox(), shown) {
            (user, Some(Value::Text(shown))) if user == shown => user,
            (user, None) => user,
            (user, shown) => format!("{user}, but it shows {shown:?}"),
        }
    }

    pub fn store(&self) -> String {
        let Some(value) = self.get(STORE, "PrimaryWebAccountId") else {
            return "nobody".into();
        };
        let user = USERS
            .iter()
            .find(|user| value == Value::Text(user.puid.into()));
        user.map_or(format!("{value:?}"), |user| user.name.into())
    }

    pub fn service_runs(&self) -> bool {
        self.fake.service(SERVICE).unwrap() == ServiceState::Running
    }
}

impl Progress for Pc {
    fn step(&self, step: Step) {
        lock(&self.steps).push(step);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn says_signed_in(&self) -> bool {
        false
    }
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}
