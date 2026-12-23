//! A PC with one of the 27 launchers. Its login is made of real files, and of registry values and
//! credentials in the stand-in for the system.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use raswitcher_core::accounts::{Account, Accounts};
use raswitcher_core::error::{Error, Problem};
use raswitcher_core::jobs::{Jobs, Request, Task};
use raswitcher_core::launcher::{Launcher, Progress, SignedIn, Step};
use raswitcher_core::os::fake::{Call, Fake, Running};
use raswitcher_core::os::{
    Clock, Credential, Credentials, Folder, Folders, Hive, Key, Owner, Protection, Registry,
    ServiceState, Value,
};
use raswitcher_core::picture::Pictures;
use raswitcher_core::recipe::RecipeLauncher;
use raswitcher_core::recipe::catalog::CATALOG;
use raswitcher_core::recipe::install;
use raswitcher_core::recipe::run::program_names;
use raswitcher_core::switch::{Again, Done, Stopped};
use raswitcher_core::vault::Vault;
use raswitcher_core::{fsutil, paths, registry};
use rusty_leveldb::env::Env;
use rusty_leveldb::{DB, MemEnv, Options};

use crate::samples::Sample;

/// `[` is a normal character in the name of a folder.
const GAMES: &str = "[My] Games";
/// The name of the app's own ID file in the recipes.
const ID_FILE: &str = "TcNoAccSwitcher-ID.instance";
/// In a [`Snapshot`], for a file whose content or time does not count.
const ANYTHING: &str = "anything";
const ANY_TIME: SystemTime = SystemTime::UNIX_EPOCH;

/// Everything on the PC that is not the app's own.
#[derive(Clone, PartialEq)]
pub struct Snapshot {
    files: BTreeMap<String, (Vec<u8>, SystemTime)>,
    registry: BTreeMap<String, Value>,
    credentials: BTreeMap<String, Vec<u8>>,
}

pub struct Pc {
    pub sample: &'static Sample,
    pub system: Arc<Fake>,
    pub jobs: Jobs,
    pub launchers: Vec<Box<dyn Launcher>>,
    /// The PC as it was when this account was signed in for the last time.
    pub logins: BTreeMap<String, Snapshot>,
    /// How often the launcher has written a login for this account.
    numbers: BTreeMap<String, u32>,
    pub user: Arc<User>,
    writer: Writer,
    root: tempfile::TempDir,
}

type OnChange = Rc<RefCell<dyn FnMut(&str) -> Result<(), Error>>>;

thread_local! {
    static OF_THE_SYSTEM: RefCell<Option<OnChange>> = const { RefCell::new(None) };
}

/// Nothing steps in any more.
pub fn change_freely() {
    fsutil::before_change(None);
    OF_THE_SYSTEM.set(None);
}

/// The files and the system of a PC at one moment.
pub struct Copy {
    root: tempfile::TempDir,
    system: Fake,
}

/// Each with what was about to change.
pub type Copies = Arc<Mutex<Vec<(String, Copy)>>>;

impl Copy {
    fn of(system: &Fake, from: &Path) -> Self {
        let root = tempfile::tempdir().unwrap();
        copy_folder(from, root.path());
        Self {
            system: system.copy_to(root.path()),
            root,
        }
    }
}

/// The user in front of the window.
#[derive(Default)]
pub struct User {
    says_signed_in: AtomicBool,
    cancels: AtomicBool,
}

impl Progress for User {
    fn step(&self, _step: Step) {}

    fn cancelled(&self) -> bool {
        self.cancels.load(Ordering::SeqCst)
    }

    fn says_signed_in(&self) -> bool {
        self.says_signed_in.swap(false, Ordering::SeqCst)
    }
}

/// Where a place of the table is.
enum Place<'a> {
    File(PathBuf),
    Protected(PathBuf),
    Database(PathBuf),
    Registry(&'a str),
    Credential(&'a str),
}

impl Pc {
    /// Nobody is signed in to the launcher.
    pub fn new(sample: &'static Sample) -> Self {
        fsutil::do_not_wait_for_disk();
        let root = tempfile::tempdir().unwrap();
        let system = Fake::new(root.path());
        let pc = Self::with(sample, root, system);
        match install::package(CATALOG.recipe(sample.key).unwrap()) {
            Some(family) => {
                let folder = pc.root.path().join("WindowsApps").join(family);
                fs::create_dir_all(&folder).unwrap();
                pc.system.install_package(family, folder);
            }
            None => write_file(&pc.writer.program(), b"program", pc.system.now().into()),
        }
        for (number, place) in (0..).zip(sample.others) {
            pc.writer.put(&pc.system, place, "stays", number);
        }
        pc
    }

    fn with(sample: &'static Sample, root: tempfile::TempDir, system: Fake) -> Self {
        let system = Arc::new(system);
        let app = system.folder(Folder::Local).unwrap().join("RASwitcher");
        let writer = Writer {
            sample,
            root: root.path().into(),
        };
        let mut pc = Self {
            sample,
            writer,
            jobs: Jobs::new(app, system.clone()),
            system,
            launchers: Vec::new(),
            logins: BTreeMap::new(),
            numbers: BTreeMap::new(),
            user: Arc::default(),
            root,
        };
        pc.use_pictures(pc.jobs.pictures.clone());
        pc.let_the_launcher_start();
        pc
    }

    /// Starts the app with these pictures.
    pub fn use_pictures(&mut self, pictures: Pictures) {
        let vault = Vault::new(self.app().join("Vault"), self.system.clone());
        let chosen = [(self.sample.key.to_owned(), self.writer.program())].into();
        let search = Arc::new(install::Search::new(chosen));
        let system = self.system.clone();
        let launcher =
            RecipeLauncher::new(self.sample.key, system, vault, search, pictures.clone());
        self.launchers = vec![Box::new(launcher.unwrap())];
        self.jobs.pictures = pictures;
    }

    /// Coyote and Grizzly are saved, both by the jobs of the app. Grizzly is signed in, and the
    /// launcher is closed.
    pub fn with_two_accounts(sample: &'static Sample) -> Self {
        Self::new(sample).and_two_accounts()
    }

    pub fn and_two_accounts(self) -> Self {
        let mut pc = self;
        let sample = pc.sample;
        pc.sign_in("coyote");
        // The app gives this account its ID here, if it has to.
        let done = pc.add("grizzly");
        assert!(done.starts_with("signed in"), "{}: {done}", sample.key);
        pc.close_launcher();
        pc.remember("grizzly");
        // The first account got its ID file after its login was made.
        let coyote = pc.switch_to("coyote");
        assert_eq!(coyote, "switched to coyote", "{}", sample.key);
        pc.close_launcher();
        pc.remember("coyote");
        let grizzly = pc.switch_to("grizzly");
        assert_eq!(grizzly, "switched to grizzly", "{}", sample.key);
        pc.close_launcher();
        pc.remember("grizzly");
        pc
    }

    /// The same PC in another folder, as if the app had been ended at this moment.
    pub fn copied(&self) -> Self {
        self.started_from(Copy::of(&self.system, self.root.path()))
    }

    /// The app is started on a copy of this PC.
    pub fn started_from(&self, copy: Copy) -> Self {
        let mut copy = Self::with(self.sample, copy.root, copy.system);
        copy.logins = self.logins.clone();
        copy.numbers = self.numbers.clone();
        copy
    }

    /// The programs that the recipe names, without the service.
    fn programs(&self) -> Vec<String> {
        let mut names = program_names(CATALOG.recipe(self.sample.key).unwrap());
        names.retain(|name| {
            self.sample
                .service
                .is_none_or(|(_, program)| program != name)
        });
        names
    }

    /// Some launchers start another program, and the apps of the Store have names of their own.
    fn let_the_launcher_start(&self) {
        let programs = self.programs();
        let name = programs.last().unwrap();
        let Some((_, started)) = self.sample.program.rsplit_once('\\') else {
            let family = install::package(CATALOG.recipe(self.sample.key).unwrap()).unwrap();
            let folder = self.root.path().join("WindowsApps").join(family);
            let running = Running::new(folder.join(name));
            self.system.before(Call::OpenPackage, move |system| {
                system.run(running.clone());
                Ok(())
            });
            return;
        };
        if !programs
            .iter()
            .any(|name| name.eq_ignore_ascii_case(started))
        {
            let running = Running::new(self.writer.program().with_file_name(name));
            self.system.on_start(started, move |system| {
                system.run(running.clone());
                Ok(())
            });
        }
    }

    pub fn app(&self) -> PathBuf {
        self.jobs.folder().to_owned()
    }

    pub fn close_launcher(&self) {
        for name in self.programs() {
            self.system.end(&name);
        }
        let started = self.writer.program();
        self.system
            .end(&started.file_name().unwrap().to_string_lossy());
    }

    // The launcher's side

    /// The user types a password into the launcher, or the launcher gives out a new login.
    pub fn sign_in(&mut self, user: &str) {
        let number = self.numbers.get(user).copied().unwrap_or_default();
        if number > 0 {
            for (place, _) in self.sample.login {
                self.writer
                    .delete(&self.system, &filled(place, user, number));
            }
        }
        self.numbers.insert(user.into(), number + 1);
        self.writer.write_login(&self.system, user, number + 1);
    }

    /// The user signs out in the launcher.
    pub fn sign_out(&self, user: &str) {
        let number = self.numbers[user];
        for (place, text) in self.sample.signs_out {
            let place = filled(place, user, number);
            match text {
                Some(text) => self.writer.put(&self.system, &place, text, 0),
                None => self.writer.delete(&self.system, &place),
            }
        }
    }

    // What the PC looks like

    pub fn remember(&mut self, user: &str) {
        self.logins.insert(user.into(), self.snapshot());
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut files = BTreeMap::new();
        add_files(self.root.path(), self.root.path(), &self.app(), &mut files);
        let registry = self.system.registry().into_iter();
        let registry = registry.filter(|(key, ..)| key.hive == Hive::CurrentUser);
        let registry = registry.map(|(key, name, value)| {
            let place = format!("{:?}\\{}:{name}", key.hive, key.path).to_lowercase();
            (place, value)
        });
        let credentials = self.system.all_credentials().into_iter();
        Snapshot {
            files,
            registry: registry.collect(),
            credentials: credentials.map(|c| (c.target, c.secret)).collect(),
        }
    }

    /// Everything that the next job finds: the launcher's side, the app's own files, what was left aside
    /// or half written, every folder, the whole registry, and which programs and services run. The
    /// saved logins are unpacked, because their encryption is different each time. The log is left out,
    /// because no job reads it.
    pub fn everything(&self) -> (Snapshot, BTreeMap<String, Vec<u8>>) {
        let files_in = |folder: &Path| {
            let mut files = BTreeMap::new();
            add_files(folder, folder, Path::new(""), &mut files);
            files
        };
        let key = self.sample.key;
        let vault = format!("Vault/{}/", paths::windows_file_name(key, None));
        let registry = self.system.registry().into_iter();
        let others = registry.map(|value| format!("{value:?}"));
        let others = others.chain(self.system.programs_and_services());
        let mut found: BTreeMap<_, _> = others.map(|name| (name, Vec::new())).collect();
        for (name, path) in self.paths() {
            if path.is_dir() {
                found.insert(format!("{name}/"), Vec::new());
            } else if is_unfinished(&name) {
                found.insert(name, fs::read(path).unwrap());
            }
        }
        for (name, (data, _)) in files_in(&self.app()) {
            if let Some(login) = name.strip_prefix(&vault) {
                let opened = self.jobs.vault.open(key, login).unwrap();
                for (file, (data, time)) in files_in(opened.path()) {
                    let data = [&data[..], format!("{time:?}").as_bytes()].concat();
                    found.insert(format!("{name}/{file}"), data);
                }
            } else if !name.starts_with("Logs/") {
                found.insert(name, data);
            }
        }
        (self.snapshot(), found)
    }

    /// The PC with this account after its login was away and has come back. If the user has cancelled
    /// a new sign-in, only files that several logins share are different.
    fn expected(&self, user: &str, cancelled: bool) -> Snapshot {
        let mut expected = self.logins[user].clone();
        let number = self.numbers[user];
        for (place, text) in self.sample.comes_back_as {
            let name = |place: &str| match self
                .writer
                .place(&self.system, &filled(place, user, number))
            {
                Place::File(path) => self.name_of(&path),
                _ => unreachable!("only files are different"),
            };
            let is_shared = |text: &&str| text.starts_with('=') || text.starts_with("any time:");
            if cancelled && !text.as_ref().is_some_and(is_shared) {
                continue;
            }
            let text = text.map(|text| filled(text, user, number));
            let Some(text) = text else {
                expected.files.remove(&name(place));
                continue;
            };
            let new = match (text.strip_prefix('='), text.strip_prefix("any time:")) {
                (Some(other), _) => expected.files[&name(other)].clone(),
                (_, Some(text)) => (text.into(), ANY_TIME),
                _ if text == ANYTHING => (ANYTHING.into(), ANY_TIME),
                _ => (text.into_bytes(), expected.files[&name(place)].1),
            };
            expected.files.insert(name(place), new);
        }
        expected
    }

    fn name_of(&self, path: &Path) -> String {
        let below = path.strip_prefix(self.root.path()).unwrap();
        below.to_string_lossy().replace('\\', "/")
    }

    /// What is different from the login of this account. Empty if there is nothing.
    pub fn differences(&self, user: &str) -> String {
        self.snapshot().differences(&self.expected(user, false))
    }

    /// Empty if the login is exactly as it was, or exactly as after it has come back. Files that a job
    /// has moved aside do not count.
    pub fn damage(&self, user: &str) -> String {
        let mut now = self.snapshot();
        now.files.retain(|name, _| !name.contains("/.raswitcher-"));
        let as_it_was = self.logins[user].clone();
        let whole = [
            as_it_was,
            self.expected(user, true),
            self.expected(user, false),
        ];
        let damage = whole.map(|whole| now.differences(&whole));
        if damage.iter().any(String::is_empty) {
            return String::new();
        }
        damage.join("or ")
    }

    pub fn differences_after_cancel(&self, user: &str) -> String {
        self.snapshot().differences(&self.expected(user, true))
    }

    pub fn has_file_with(&self, text: &str) -> bool {
        let files = self.snapshot().files.into_values();
        files.into_iter().any(|(data, _)| data == text.as_bytes())
    }

    /// Whose login is there: an account, `nobody`, or `a mix`.
    pub fn state(&self) -> String {
        let users = self.logins.keys();
        let mut same = users.filter(|user| self.damage(user).is_empty());
        if let Some(user) = same.next() {
            return user.clone();
        }
        let left = self.left_of_login();
        if left.is_empty() {
            "nobody".into()
        } else {
            format!("a mix of {left:?}")
        }
    }

    /// The files, registry values and credentials that a login has and that are there now.
    pub fn left_of_login(&self) -> Vec<String> {
        let now = self.snapshot();
        let mut others = Vec::new();
        for place in self.sample.others {
            others.push(match self.writer.place(&self.system, place) {
                Place::File(path) => self.name_of(&path),
                Place::Registry(place) => {
                    let place = registry::parse(place).unwrap();
                    format!("{:?}\\{}:{}", place.key.hive, place.key.path, place.name)
                        .to_lowercase()
                }
                _ => unreachable!("not used in the table"),
            });
        }
        let program = self.writer.program();
        if program.is_file() {
            others.push(self.name_of(&program));
        }
        let names = now.files.into_keys();
        let names = names.chain(now.registry.into_keys());
        let names = names.chain(now.credentials.into_keys());
        names.filter(|name| !others.contains(name)).collect()
    }

    /// How many logins the app has saved.
    pub fn saved_logins(&self) -> usize {
        let folder = self
            .app()
            .join("Vault")
            .join(paths::windows_file_name(self.sample.key, None));
        fs::read_dir(folder).unwrap().count()
    }

    pub fn files_in_the_saved_login(&self, user: &str) -> Vec<String> {
        let files = self.jobs.vault.files(self.sample.key, &self.file_of(user));
        files.unwrap().into_keys().collect()
    }

    pub fn damage_the_saved_login(&self, user: &str) {
        let folder = self
            .app()
            .join("Vault")
            .join(paths::windows_file_name(self.sample.key, None));
        fs::write(folder.join(self.file_of(user)), "damaged").unwrap();
    }

    fn file_of(&self, user: &str) -> String {
        let accounts = self.jobs.accounts.read().unwrap();
        accounts
            .find(self.sample.key, &self.id(user))
            .unwrap()
            .file
            .clone()
    }

    /// Leaves a file in each folder of the login that the app writes to, as if it had been ended
    /// meanwhile. Returns how many.
    pub fn leave_unfinished_files(&self) -> usize {
        let mut folders = BTreeSet::new();
        for (place, _) in self.sample.login {
            // Only a new sign-in moves these away, and nothing is written there.
            if self
                .sample
                .comes_back_as
                .contains(&(place, Some("anything")))
            {
                continue;
            }
            let place = filled(place, "grizzly", self.numbers["grizzly"]);
            if let Place::File(path) | Place::Protected(path) | Place::Database(path) =
                self.writer.place(&self.system, &place)
            {
                folders.insert(path.parent().unwrap().to_owned());
            }
        }
        folders.retain(|folder| folder.is_dir());
        for folder in &folders {
            fs::write(folder.join(".raswitcher-12-3.tmp"), "half a file").unwrap();
        }
        folders.len()
    }

    /// The service of the launcher runs, and Windows can stop and start it.
    pub fn run_the_service(&self) {
        let (service, program) = self.sample.service.unwrap();
        let file = self.writer.program().with_file_name(program);
        let key = Key::new(
            Hive::LocalMachine,
            format!(r"SYSTEM\CurrentControlSet\Services\{service}"),
        );
        let command = format!(r#""C:\Games\{program}" -run"#);
        self.system
            .set_value(&key, "ImagePath", &Value::Text(command))
            .unwrap();
        self.system.set_service(service, ServiceState::Running);
        let running = Running {
            owner: Owner::System,
            ..Running::new(file)
        };
        self.system.run(running.clone());
        self.system.before(Call::StopService, move |system| {
            system.end(program);
            Ok(())
        });
        self.system.before(Call::StartService, move |system| {
            system.run(running.clone());
            Ok(())
        });
    }

    pub fn open_for_another_user(&self) {
        let folder = self.launchers[0].find().unwrap().folder;
        self.system.run(Running {
            owner: Owner::OtherUser,
            ..Running::new(folder.join(&self.programs()[0]))
        });
    }

    /// What a job must not leave behind: files aside, half written ones, and unencrypted logins.
    pub fn unfinished(&self) -> Vec<String> {
        let names = self.paths().into_iter().map(|(name, _)| name);
        names.filter(|name| is_unfinished(name)).collect()
    }

    /// All files and folders on the PC with their names.
    fn paths(&self) -> Vec<(String, PathBuf)> {
        let mut found = Vec::new();
        let mut folders = vec![self.root.path().to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path.clone());
                }
                found.push((self.name_of(&path), path));
            }
        }
        found
    }

    /// Every place that the launcher uses and that has something of this account.
    pub fn traces_for_the_launcher(&self, user: &str) -> Vec<String> {
        let mut traces = self.traces_of(user);
        let app = self.name_of(&self.app());
        traces.retain(|trace| !trace.starts_with(&app) && !trace.contains("/.raswitcher-"));
        traces
    }

    /// Every place that has something of this account, also in the app's own folder.
    pub fn traces_of(&self, user: &str) -> Vec<String> {
        let mut words = vec![user.to_owned(), id_of(user), hex(user), hex(&id_of(user))];
        words.push(jwt(user));
        let has_word = |data: &[u8]| {
            let text = String::from_utf8_lossy(data).to_lowercase();
            words.iter().any(|word| text.contains(&word.to_lowercase()))
        };
        let mut files = BTreeMap::new();
        add_files(
            self.root.path(),
            self.root.path(),
            Path::new(""),
            &mut files,
        );
        let mut found: Vec<_> = files
            .into_iter()
            .filter(|(name, (data, _))| {
                has_word(name.as_bytes())
                    || has_word(data)
                    || self
                        .system
                        .unprotect(data)
                        .is_ok_and(|data| has_word(&data))
            })
            .map(|(name, _)| name)
            .collect();
        for (key, name, value) in self.system.registry() {
            let text = match &value {
                Value::Binary(data) => data.clone(),
                value => format!("{value:?}").into_bytes(),
            };
            if has_word(name.as_bytes()) || has_word(&text) {
                found.push(format!("{}:{name}", key.path));
            }
        }
        let credentials = self.system.all_credentials().into_iter();
        found.extend(
            credentials
                .filter(|c| has_word(&c.secret))
                .map(|c| c.target),
        );
        found
    }

    // The app's side

    pub fn signed_in(&self) -> SignedIn {
        self.launchers[0].signed_in().unwrap()
    }

    /// The ID in the app's list. The labels tell the accounts apart when the app makes the IDs.
    pub fn id(&self, user: &str) -> String {
        self.account(user).id
    }

    pub fn account(&self, user: &str) -> Account {
        let accounts = self.jobs.accounts.read().unwrap();
        let accounts = accounts.of(self.sample.key);
        let account = accounts.iter().find(|account| account.label == user);
        account.cloned().unwrap_or_else(|| Account {
            id: format!("no {user} in {accounts:?}"),
            ..Account::default()
        })
    }

    pub fn run(&mut self, task: Task) -> String {
        self.run_with(task, &[])
    }

    pub fn run_with(&mut self, task: Task, agreed: &[Problem]) -> String {
        let mut request = Request::new(task);
        for problem in agreed {
            request.answers.agree(problem.clone());
        }
        // Without this a mistake in the waiting would let the test run forever.
        let user = self.user.clone();
        user.cancels.store(false, Ordering::SeqCst);
        let begin = self.system.now();
        self.system.after(Duration::from_secs(600), move |_| {
            user.cancels.store(true, Ordering::SeqCst);
        });
        let result = self.jobs.run(&mut self.launchers, &request, &*self.user);
        assert!((self.system.now() - begin).whole_seconds() < 600);
        // The event must not fall into the next job.
        self.system.pass(Duration::from_secs(700));
        self.user.cancels.store(false, Ordering::SeqCst);
        in_words(&result)
    }

    pub fn switch_to(&mut self, user: &str) -> String {
        let task = self.switch_task(user);
        self.run(task)
    }

    pub fn switch_task(&self, user: &str) -> Task {
        Task::Switch {
            launcher: self.sample.key.into(),
            account: self.id(user),
            wish: None,
        }
    }

    /// The user signs in with this account after 3 seconds, and says so after 5.
    pub fn add(&mut self, user: &str) -> String {
        self.numbers.insert(user.into(), 1);
        self.signs_in_soon(user);
        let done = self.run(self.add_task());
        self.label_new_accounts(user);
        done
    }

    pub fn add_task(&self) -> Task {
        Task::Add {
            launcher: self.sample.key.into(),
        }
    }

    pub fn signs_in_soon(&self, user: &str) {
        let name = user.to_owned();
        let writer = self.writer.clone();
        let number = self.numbers.get(user).copied().unwrap_or(1);
        self.system.after(Duration::from_secs(3), move |system| {
            writer.write_login(system, &name, number);
        });
        let user = self.user.clone();
        self.system.after(Duration::from_secs(5), move |_| {
            user.says_signed_in.store(true, Ordering::SeqCst);
        });
    }

    /// Calls `step` before each change of the login from now on: of files and folders
    /// outside of the app's own folder, of the registry, of credentials and of services. Also before
    /// the launcher is closed or started. An error of it takes the place of the change.
    pub fn before_each_change(&self, step: impl FnMut(&str) -> Result<(), Error> + 'static) {
        let step: OnChange = Rc::new(RefCell::new(step));
        let app = self.app();
        // The jobs of a test run in one thread.
        let of_files = step.clone();
        fsutil::before_change(Some(Box::new(move |path| {
            if path.starts_with(&app) {
                return Ok(());
            }
            let result = (of_files.borrow_mut())(&path.to_string_lossy());
            result.map_err(|_| std::io::ErrorKind::StorageFull.into())
        })));
        OF_THE_SYSTEM.set(Some(step));
        for call in [
            Call::Close,
            Call::Start,
            Call::OpenPackage,
            Call::SetValue,
            Call::DeleteValue,
            Call::WriteCredential,
            Call::DeleteCredential,
        ] {
            self.system.before(call, move |_| {
                let step = OF_THE_SYSTEM.with_borrow(Clone::clone);
                step.map_or(Ok(()), |step| (step.borrow_mut())(&format!("{call:?}")))
            });
        }
    }

    /// Takes a copy of the PC before each change of the login from now on.
    pub fn copies_before_each_change(&self) -> Copies {
        let copies = Copies::default();
        let (kept, system) = (copies.clone(), self.system.clone());
        let root = self.root.path().to_owned();
        self.before_each_change(move |change| {
            let copy = Copy::of(&system, &root);
            kept.lock().unwrap().push((change.to_owned(), copy));
            Ok(())
        });
        copies
    }

    /// The PC as it is after 2 seconds in the next job.
    pub fn copy_soon(&self) -> Copies {
        let copies = Copies::default();
        let (kept, root) = (copies.clone(), self.root.path().to_owned());
        self.system.after(Duration::from_secs(2), move |system| {
            let copy = Copy::of(system, &root);
            kept.lock().unwrap().push(("waiting".into(), copy));
        });
        copies
    }

    pub fn cancels_soon(&self) {
        let user = self.user.clone();
        self.system.after(Duration::from_secs(3), move |_| {
            user.cancels.store(true, Ordering::SeqCst);
        });
    }

    /// The account without a label is the one that has just been saved. If there are two, the first
    /// one was there before.
    fn label_new_accounts(&self, new: &str) {
        let key = self.sample.key;
        let accounts = self.jobs.accounts.read().unwrap();
        let unnamed = accounts.of(key).iter().filter(|a| a.label.is_empty());
        let unnamed: Vec<_> = unnamed.map(|account| account.id.clone()).collect();
        let names: &[&str] = if unnamed.len() == 2 {
            &["coyote", new]
        } else {
            &[new]
        };
        for (id, name) in unnamed.iter().zip(names) {
            let label = |a: &mut Accounts| a.set_label(key, id, name);
            self.jobs.accounts.change(label).unwrap();
        }
    }
}

/// Does what the launcher does with its files. An event of the made-up system can keep it.
#[derive(Clone)]
struct Writer {
    sample: &'static Sample,
    root: PathBuf,
}

impl Writer {
    fn program(&self) -> PathBuf {
        let program = self.sample.program.split('\\');
        program.fold(self.root.join(GAMES), |path, name| path.join(name))
    }

    fn place<'a>(&self, system: &Fake, raw: &'a str) -> Place<'a> {
        let file = |raw: &str| {
            let program = self.program();
            let context = paths::Context {
                launcher_folder: &program.parent().unwrap().to_string_lossy(),
                ..paths::Context::default()
            };
            PathBuf::from(paths::expand_with(raw, system, &context).unwrap())
        };
        match raw.split_once(':') {
            Some(("REG", place)) => Place::Registry(place),
            Some(("CRED", target)) => Place::Credential(target),
            Some(("DPAPI", path)) => Place::Protected(file(path)),
            Some(("LEVELDB", path)) => Place::Database(file(path)),
            _ => Place::File(file(raw)),
        }
    }

    /// Writes a part of a login. The first one is the newest.
    fn put(&self, system: &Fake, place: &str, text: &str, number: u64) {
        let time = SystemTime::from(system.now()) - Duration::from_secs(number);
        match self.place(system, place) {
            Place::File(path) => write_file(&path, text.as_bytes(), time),
            Place::Protected(path) => {
                write_file(&path, &system.protect(text.as_bytes()).unwrap(), time);
            }
            Place::Database(folder) => {
                let _ = fs::remove_dir_all(&folder);
                for (name, data) in database(text) {
                    write_file(&folder.join(name), &data, time);
                }
            }
            Place::Registry(place) => {
                let place = registry::parse(place).unwrap();
                let value = match text.split_once(':') {
                    Some(("hex", text)) => Value::Binary(text.as_bytes().to_vec()),
                    Some(("dword", number)) => Value::Dword(number.parse().unwrap()),
                    _ => Value::Text(text.into()),
                };
                system.set_value(&place.key, &place.name, &value).unwrap();
            }
            Place::Credential(target) => {
                let credential = Credential {
                    target: target.into(),
                    user: "login".into(),
                    secret: text.as_bytes().to_vec(),
                    persist: 2,
                    alias: String::new(),
                    comment: String::new(),
                };
                system.write_credential(&credential).unwrap();
            }
        }
    }

    fn delete(&self, system: &Fake, place: &str) {
        match self.place(system, place) {
            Place::File(path) | Place::Protected(path) | Place::Database(path) => {
                fsutil::remove(&path).unwrap();
            }
            Place::Registry(place) => {
                let place = registry::parse(place).unwrap();
                system.delete_value(&place.key, &place.name).unwrap();
            }
            Place::Credential(target) => system.delete_credential(target).unwrap(),
        }
    }

    fn write_login(&self, system: &Fake, user: &str, number: u32) {
        for (order, (place, text)) in (0..).zip(self.sample.login) {
            let place = filled(place, user, number);
            let text = if text.is_empty() {
                format!("{user} {number} in {place}")
            } else {
                filled(text, user, number)
            };
            self.put(system, &place, &text, order);
        }
    }
}

/// The ID that the launcher gives this account.
pub fn id_of(user: &str) -> String {
    let number: u32 = user.bytes().map(u32::from).sum();
    format!("0a1b2c3d-0000-4000-8000-{number:012}")
}

fn hex(text: &str) -> String {
    text.bytes().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").unwrap();
        hex
    })
}

fn jwt(user: &str) -> String {
    let id = id_of(user);
    let name = format!(r#"{{"game_name":"{user}","tag_line":"EUW"}}"#);
    let claims = format!(r#"{{"sub":"{id}","acct":{name}}}"#);
    let parts = [r#"{"alg":"none"}"#, &claims, "signature"];
    parts
        .map(|part| BASE64_URL_SAFE_NO_PAD.encode(part))
        .join(".")
}

fn filled(text: &str, user: &str, number: u32) -> String {
    text.replace("{jwt of jellyfish}", &jwt("jellyfish"))
        .replace("{jwt}", &jwt(user))
        .replace("{mail}", &format!("{user}@example.com"))
        .replace("{user}", user)
        .replace("{id}", &id_of(user))
        .replace("{n}", &number.to_string())
}

fn write_file(path: &Path, data: &[u8], time: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// The files of a database with one value, written as `<key>=<value>`.
fn database(text: &str) -> Vec<(String, Vec<u8>)> {
    let env: Rc<Box<dyn Env>> = Rc::new(Box::new(MemEnv::new()));
    let folder = Path::new("made-up");
    let options = Options {
        env: env.clone(),
        ..Options::default()
    };
    let (key, value) = text.split_once('=').unwrap();
    let mut database = DB::open(folder, options).unwrap();
    let value = format!("\u{1}{value}");
    database.put(key.as_bytes(), value.as_bytes()).unwrap();
    database.close().unwrap();
    let names = env.children(folder).unwrap().into_iter();
    let names = names.map(|name| name.file_name().unwrap().to_string_lossy().into_owned());
    names
        .map(|name| {
            let mut data = Vec::new();
            let mut file = env.open_sequential_file(&folder.join(&name)).unwrap();
            file.read_to_end(&mut data).unwrap();
            (name, data)
        })
        .collect()
}

/// Copies files with their times.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            let time = entry.metadata().unwrap().modified().unwrap();
            write_file(&target, &fs::read(entry.path()).unwrap(), time);
        }
    }
}

fn is_unfinished(name: &str) -> bool {
    name.contains(".raswitcher") || name.contains("Vault/work/")
}

fn add_files(
    root: &Path,
    folder: &Path,
    leave_out: &Path,
    files: &mut BTreeMap<String, (Vec<u8>, SystemTime)>,
) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        // `Pc::unfinished` looks for these.
        if path == leave_out || fsutil::is_unfinished(path.file_name().unwrap()) {
            continue;
        }
        if path.is_dir() {
            add_files(root, &path, leave_out, files);
            continue;
        }
        let name = path.strip_prefix(root).unwrap().to_string_lossy();
        // The app itself writes this file, and not with the clock of the made-up PC.
        let time = if name.ends_with(ID_FILE) {
            ANY_TIME
        } else {
            path.metadata().unwrap().modified().unwrap()
        };
        let data = fs::read(&path).unwrap();
        files.insert(name.replace('\\', "/"), (data, time));
    }
}

impl Snapshot {
    /// One line for each place that is not as in `expected`.
    pub fn differences(&self, expected: &Self) -> String {
        let mut lines = String::new();
        let names: BTreeSet<_> = self.files.keys().chain(expected.files.keys()).collect();
        for name in names {
            let line = match (self.files.get(name), expected.files.get(name)) {
                (Some(_), None) => "is there",
                (None, Some(_)) => "is gone",
                (Some(_), Some((then, _))) if then == ANYTHING.as_bytes() => continue,
                (Some((now, _)), Some((then, _))) if now != then => "has another content",
                (Some((_, now)), Some((_, then))) if now != then && *then != ANY_TIME => {
                    "has another time"
                }
                _ => continue,
            };
            writeln!(lines, "{name} {line}").unwrap();
        }
        if self.registry != expected.registry {
            let (now, then) = (&self.registry, &expected.registry);
            writeln!(lines, "the registry is {now:?} and not {then:?}").unwrap();
        }
        if self.credentials != expected.credentials {
            lines.push_str("the credentials are different\n");
        }
        lines
    }
}

/// How a job has ended, in a few words.
fn in_words(result: &Result<Done, Stopped>) -> String {
    let shown = |account: &raswitcher_core::accounts::Account| {
        let label = Some(&account.label).filter(|label| !label.is_empty());
        label.unwrap_or(&account.id).clone()
    };
    match result {
        Ok(Done::Switched {
            account, confirmed, ..
        }) => {
            let sure = if *confirmed { "" } else { ", not confirmed" };
            format!("switched to {}{sure}", shown(account))
        }
        Ok(Done::SignedIn { account, .. }) => format!("signed in {}", shown(account)),
        Ok(Done::PutBack(account)) => {
            let account = account.as_ref().map_or("nobody".into(), shown);
            format!("put back {account}")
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
