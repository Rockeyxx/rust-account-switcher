//! A made-up launcher with real files and the stand-in for the system.
//!
//! Its login is two files and a registry value. At every start the launcher takes the login and
//! gives out a new one, as real launchers do, so an older copy of the login does not work any more.
//! This way a test sees whether the app has kept the newest login of each account.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use raswitcher_core::accounts::Account;
use raswitcher_core::error::{Error, Problem, Result};
use raswitcher_core::fsutil;
use raswitcher_core::journal::{Before, Note};
use raswitcher_core::launcher::{
    Confirmation, Forgotten, Found, Job, Known, Launcher, Progress, Saving, SignedIn, Step,
};
use raswitcher_core::os::fake::{Fake, Running};
use raswitcher_core::os::{
    Clock, Close, CloseMethod, Folder, Folders, Hive, Key, Owner, Programs, Registry, Start, Value,
    running,
};
use raswitcher_core::vault::{Vault, WorkFolder, random_name};
use time::OffsetDateTime;

pub const KEY: &str = "Riot Games";
pub const PROGRAM: &str = "launcher.exe";
/// The files of the login. `login.dat` names the account.
const FILES: [&str; 2] = ["settings.ini", "login.dat"];
/// The app's own ID file, for the launchers without a readable ID.
const ID_FILE: &str = "id.txt";
const NEEDED: u64 = 1000;

/// What is special about the launcher in a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// The app makes the ID.
    pub own_ids: bool,
    /// It notices a sign-in by itself, and it shows whether a login was accepted.
    pub like_steam: bool,
    /// The user signs out by hand.
    pub like_xbox: bool,
    pub closes_before_save: bool,
    /// The user signs in without "Remember me".
    pub not_remembered: bool,
    /// `write` cannot write the name of the account last.
    pub names_halves: bool,
}

/// What a test does at a moment of the job. An error makes the launcher's function fail there.
type Act = Box<dyn FnOnce(&Scene) -> Result<()> + Send>;

/// The system refuses something with this code.
pub fn fail(code: i32) -> impl FnOnce(&Scene) -> Result<()> + Send + 'static {
    move |_| {
        Err(Error::System {
            tried: "made-up error".into(),
            source: io::Error::from_raw_os_error(code),
        })
    }
}

/// The launcher finds this problem.
pub fn stop_with(problem: Problem) -> impl FnOnce(&Scene) -> Result<()> + Send + 'static {
    move |_| Err(problem.into())
}

/// Takes a copy of the PC, as if the app had been ended here.
pub fn end_app(scene: &Scene) -> Result<()> {
    let copy = scene.copied();
    *lock(&scene.copy) = Some(copy);
    Ok(())
}

/// The app crashes. It prints nothing, unlike `panic!`.
pub fn crash(_: &Scene) -> Result<()> {
    std::panic::resume_unwind(Box::new("a crash on purpose"))
}

/// The user or Windows starts the launcher.
pub fn launcher_starts(scene: &Scene) -> Result<()> {
    scene.open_launcher();
    Ok(())
}

/// Everything that a test and the launcher share.
pub struct Scene {
    pub style: Style,
    pub pc: Arc<Fake>,
    pub root: PathBuf,
    /// The number of the newest login of each account, as the launcher's server knows it.
    newest: Mutex<BTreeMap<String, u32>>,
    plan: Mutex<Vec<(String, Act)>>,
    pub moments: Mutex<Vec<String>>,
    pub steps: Mutex<Vec<Step>>,
    copy: Mutex<Option<World>>,
    /// When the user has last signed in, as the launcher's own log says.
    last_sign_in: Mutex<Option<OffsetDateTime>>,
    pub cancel: AtomicBool,
    pub says_signed_in: AtomicBool,
}

/// A PC with its folder, which is deleted at the end.
pub struct World {
    pub scene: Arc<Scene>,
    _folder: tempfile::TempDir,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn user_key() -> Key {
    Key::new(Hive::CurrentUser, r"Software\Made Up")
}

impl World {
    pub fn new(style: Style) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let pc = Fake::new(folder.path());
        let world = Self {
            scene: Scene::new(style, pc, folder.path()),
            _folder: folder,
        };
        let scene = &world.scene;
        fs::create_dir_all(scene.launcher()).unwrap();
        fs::create_dir_all(scene.data()).unwrap();
        fs::write(scene.launcher().join(PROGRAM), "").unwrap();
        world
    }
}

impl Scene {
    fn new(style: Style, pc: Fake, root: &Path) -> Arc<Self> {
        let scene = Arc::new(Self {
            style,
            pc: Arc::new(pc),
            root: root.into(),
            newest: Mutex::default(),
            plan: Mutex::default(),
            moments: Mutex::default(),
            steps: Mutex::default(),
            copy: Mutex::default(),
            last_sign_in: Mutex::default(),
            cancel: AtomicBool::new(false),
            says_signed_in: AtomicBool::new(false),
        });
        let launcher = Arc::downgrade(&scene);
        scene.pc.on_start(PROGRAM, move |_| {
            if let Some(scene) = launcher.upgrade() {
                scene.use_login();
            }
            Ok(())
        });
        scene
    }

    pub fn app(&self) -> PathBuf {
        self.pc.folder(Folder::Local).unwrap().join("RASwitcher")
    }

    pub fn launcher(&self) -> PathBuf {
        self.pc
            .folder(Folder::ProgramFiles)
            .unwrap()
            .join("Made Up")
    }

    pub fn data(&self) -> PathBuf {
        self.pc.folder(Folder::Roaming).unwrap().join("Made Up")
    }

    pub fn plan(&self, moment: &str, act: impl FnOnce(&Self) -> Result<()> + Send + 'static) {
        lock(&self.plan).push((moment.into(), Box::new(act)));
    }

    pub fn take_copy(&self) -> World {
        lock(&self.copy).take().expect("the moment never came")
    }

    pub fn everything_happened(&self) -> bool {
        lock(&self.plan).is_empty()
    }

    /// Marks a point in the job, and does what the test has planned for it. The second time in a
    /// job it is called `save 2`, and on the way back `back: save`.
    pub fn moment(&self, name: &str) -> Result<()> {
        let back = lock(&self.steps).contains(&Step::GoingBack);
        let name = if back {
            format!("back: {name}")
        } else {
            name.into()
        };
        let mut moments = lock(&self.moments);
        moments.push(name.clone());
        let times = moments.iter().filter(|m| **m == name).count();
        drop(moments);
        let name = if times > 1 {
            format!("{name} {times}")
        } else {
            name
        };
        let act = {
            let mut plan = lock(&self.plan);
            let next = plan.iter().position(|(moment, _)| *moment == name);
            next.map(|next| plan.remove(next).1)
        };
        act.map_or(Ok(()), |act| act(self))
    }

    pub fn copied(&self) -> World {
        let folder = tempfile::tempdir().unwrap();
        copy_folder(&self.root, folder.path());
        let pc = self.pc.copy_to(folder.path());
        let scene = Self::new(self.style, pc, folder.path());
        lock(&scene.newest).clone_from(&lock(&self.newest));
        *lock(&scene.last_sign_in) = *lock(&self.last_sign_in);
        World {
            scene,
            _folder: folder,
        }
    }

    // What the user and the launcher do

    pub fn is_open(&self) -> bool {
        self.pc.is_running(PROGRAM)
    }

    pub fn open_launcher(&self) {
        let start = Start {
            program: self.launcher().join(PROGRAM),
            args: vec![],
            hidden: false,
        };
        self.pc.start(&start).unwrap();
    }

    pub fn close_launcher(&self) {
        self.pc.end(PROGRAM);
    }

    /// The user types a password into the launcher.
    pub fn sign_in(&self, user: &str) {
        let mut newest = lock(&self.newest);
        let number = newest.entry(user.into()).or_default();
        *number += 1;
        self.write_login(user, *number);
        *lock(&self.last_sign_in) = Some(self.pc.now());
    }

    pub fn sign_out(&self) {
        for name in FILES.into_iter().chain([ID_FILE]) {
            let _ = fs::remove_file(self.data().join(name));
        }
        self.pc.delete_value(&user_key(), "User").unwrap();
    }

    /// The servers end a login, for example after a password change.
    pub fn end_login(&self, user: &str) {
        *lock(&self.newest).get_mut(user).unwrap() += 100;
    }

    /// The launcher gives out a new login when it starts, if the old one is good.
    fn use_login(&self) {
        let Some((user, number)) = self.login() else {
            return;
        };
        let mut newest = lock(&self.newest);
        if newest.get(&user) == Some(&number) {
            newest.insert(user.clone(), number + 1);
            self.write_login(&user, number + 1);
        }
    }

    fn write_login(&self, user: &str, number: u32) {
        if !self.style.like_xbox {
            self.write_file("login.dat", &format!("{user} {number}"));
            self.write_file("settings.ini", &format!("settings of {user}"));
        }
        self.pc
            .set_value(&user_key(), "User", &Value::Text(user.into()))
            .unwrap();
    }

    /// The time comes from the clock of the made-up PC.
    fn write_file(&self, name: &str, text: &str) {
        let path = self.data().join(name);
        fs::write(&path, text).unwrap();
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(self.pc.now().into()).unwrap();
    }

    fn read_file(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.data().join(name)).ok()
    }

    fn login(&self) -> Option<(String, u32)> {
        let text = self.read_file("login.dat")?;
        let (user, number) = text.split_once(' ')?;
        Some((user.into(), number.parse().ok()?))
    }

    pub fn make_unreadable(&self) {
        self.write_file("login.dat", "?");
    }

    /// Who is signed in, in one word. A login that is not complete, or older than the newest one,
    /// says so.
    pub fn state(&self) -> String {
        let user = match self.pc.value(&user_key(), "User").unwrap() {
            Some(Value::Text(user)) => Some(user),
            _ => None,
        };
        if self.style.like_xbox {
            return user.unwrap_or("nobody".into());
        }
        let parts = (self.login(), self.read_file("settings.ini"), user);
        match parts {
            (None, None, None) => "nobody".into(),
            (Some((login, number)), Some(settings), Some(user))
                if login == user && settings == format!("settings of {user}") =>
            {
                if lock(&self.newest).get(&user) == Some(&number) {
                    user
                } else {
                    format!("{user}, signed out by the server")
                }
            }
            parts => format!("a mix: {parts:?}"),
        }
    }
}

impl Progress for Scene {
    fn step(&self, step: Step) {
        lock(&self.steps).push(step);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn says_signed_in(&self) -> bool {
        self.says_signed_in.swap(false, Ordering::SeqCst)
    }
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
            fs::copy(entry.path(), &target).unwrap();
            let file = File::options().write(true).open(target).unwrap();
            let changed = entry.metadata().unwrap().modified().unwrap();
            file.set_modified(changed).unwrap();
        }
    }
}

/// The side of the app, written the way a real launcher would be.
pub struct MadeUp {
    pub scene: Arc<Scene>,
    pub vault: Vault,
}

impl MadeUp {
    fn names() -> Vec<String> {
        vec![PROGRAM.into()]
    }

    fn file(&self, name: &str) -> PathBuf {
        self.scene.data().join(name)
    }

    /// Replaces a file with the one of this login, or deletes it if the login has none.
    fn write_file(&self, login: Option<&WorkFolder>, name: &str) -> Result<()> {
        let to = self.file(name);
        fsutil::remove(&to)?;
        let from = login.map(|folder| folder.path().join(name));
        if let Some(from) = from.filter(|from| from.is_file()) {
            fsutil::copy_file(&from, &to)?;
        }
        self.scene.moment(&format!("write after {name}"))
    }

    /// The ID of the login that is there, if it is complete.
    fn known(&self) -> Option<Known> {
        let id = if self.scene.style.like_xbox {
            match self.scene.pc.value(&user_key(), "User") {
                Ok(Some(Value::Text(user))) => user,
                _ => return None,
            }
        } else {
            self.scene.login()?.0
        };
        Some(Known {
            name: format!("Name of {id}"),
            not_remembered: self.scene.style.not_remembered,
            id,
            ..Known::default()
        })
    }
}

fn system<T>(result: io::Result<T>) -> Result<T> {
    result.map_err(Error::system(|| "made-up launcher"))
}

impl Launcher for MadeUp {
    fn key(&self) -> &str {
        KEY
    }

    fn find(&self) -> Option<Found> {
        let folder = self.scene.launcher();
        let program = folder.join(PROGRAM);
        program.is_file().then_some(Found { program, folder })
    }

    fn accounts(&self) -> Result<Vec<Known>> {
        let known = |id: &String| Known {
            id: id.clone(),
            ..Known::default()
        };
        let all = lock(&self.scene.newest).keys().map(known).collect();
        Ok(if self.scene.style.like_steam {
            all
        } else {
            Vec::new()
        })
    }

    fn signed_in(&self) -> Result<SignedIn> {
        if self.scene.style.like_xbox {
            return Ok(self.known().map_or(SignedIn::Nobody, SignedIn::Account));
        }
        if !FILES.iter().all(|name| self.file(name).is_file()) {
            return Ok(SignedIn::Nobody);
        }
        if self.scene.style.own_ids {
            return Ok(match self.scene.read_file(ID_FILE) {
                Some(id) => SignedIn::Account(Known {
                    id,
                    ..Known::default()
                }),
                None => SignedIn::New,
            });
        }
        Ok(self.known().map_or(SignedIn::Unreadable, SignedIn::Account))
    }

    fn is_open(&self) -> Result<bool> {
        let programs = running(&*self.scene.pc, &Self::names(), &self.scene.launcher())?;
        Ok(programs.iter().any(|p| p.owner == Owner::User))
    }

    fn can_sign_out(&self) -> bool {
        !self.scene.style.like_xbox
    }

    fn closes_before_save(&self) -> bool {
        self.scene.style.closes_before_save
    }

    fn can_name_half_a_login(&self) -> bool {
        self.scene.style.names_halves
    }

    fn check(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        self.scene.moment("check")?;
        let programs = running(&*self.scene.pc, &Self::names(), &self.scene.launcher())?;
        if programs.iter().any(|p| p.owner == Owner::OtherUser) {
            return Err(Problem::OpenForOtherUser.into());
        }
        if self.scene.pc.free_space(&self.scene.root)? < NEEDED {
            return Err(Problem::DiskFull {
                drive: "C".into(),
                needed: NEEDED,
            }
            .into());
        }
        match target {
            Some(target) if !self.scene.style.like_xbox => self.vault.check(KEY, &target.file),
            _ => Ok(()),
        }
    }

    fn close(&mut self, job: &Job<'_>) -> Result<()> {
        self.scene.moment("close")?;
        // As if it had waited for an update.
        if job.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        self.scene.pc.close(&Close {
            names: Self::names(),
            folder: self.scene.launcher(),
            method: CloseMethod::Ask { quit: None },
        })?;
        self.scene.moment("closed")
    }

    fn save_current(&mut self, into: &Account, _saving: Saving, _job: &Job<'_>) -> Result<Known> {
        self.scene.moment("save")?;
        if self.scene.style.like_xbox {
            return self.known().ok_or(Error::unexpected("nobody is signed in"));
        }
        let mut known = Known::default();
        if self.scene.style.own_ids {
            known.id = match self.scene.read_file(ID_FILE) {
                Some(id) => id,
                None if into.id.is_empty() => random_name()?,
                None => into.id.clone(),
            };
            self.scene.write_file(ID_FILE, &known.id);
        } else if let Some(found) = self.known() {
            known = found;
        }
        if !into.id.is_empty() && into.id != known.id {
            return Err(Error::unexpected("another account"));
        }
        let folder = self.vault.work_folder()?;
        for name in FILES.into_iter().chain([ID_FILE]) {
            let from = self.file(name);
            if from.is_file() {
                fsutil::copy_file_into(&from, folder.path())?;
            }
        }
        if let Some(Value::Text(user)) = self.scene.pc.value(&user_key(), "User")? {
            system(fs::write(folder.path().join("registry"), user))?;
        }
        self.vault.save(KEY, &into.file, folder.path())?;
        self.scene.moment("saved")?;
        Ok(known)
    }

    fn before(&self) -> Result<Before> {
        let user = match self.scene.pc.value(&user_key(), "User")? {
            Some(Value::Text(user)) => Some(user),
            _ => None,
        };
        Ok([("User".into(), user)].into())
    }

    fn write(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        self.scene.moment("write")?;
        let registry = &*self.scene.pc;
        if self.scene.style.like_xbox {
            let user = target.ok_or(Error::unexpected("nobody can be signed out"))?;
            registry.set_value(&user_key(), "User", &Value::Text(user.id.clone()))?;
            return self.scene.moment("written");
        }
        let login = match target {
            Some(target) => Some(self.vault.open(KEY, &target.file)?),
            None => None,
        };
        // The file with the name of the account goes first and comes back last, after the registry.
        let own_ids = self.scene.style.own_ids;
        let (files, name): (&[_], _) = if own_ids {
            (&FILES, ID_FILE)
        } else {
            (&FILES[..1], FILES[1])
        };
        fsutil::remove(&self.file(name))?;
        for file in files {
            self.write_file(login.as_ref(), file)?;
        }
        match &login {
            Some(folder) => {
                let user = system(fs::read_to_string(folder.path().join("registry")))?;
                registry.set_value(&user_key(), "User", &Value::Text(user))?;
            }
            None => registry.delete_value(&user_key(), "User")?,
        }
        self.scene.moment("write after registry")?;
        self.write_file(login.as_ref(), name)?;
        self.scene.moment("written")
    }

    fn start(&mut self, _quietly: bool, _job: &Job<'_>) -> Result<()> {
        self.scene.moment("start")?;
        if !self.is_open()? {
            self.scene.open_launcher();
        }
        self.scene.moment("started")
    }

    fn new_sign_in(&mut self, job: &Job<'_>) -> Result<Option<Known>> {
        self.scene.moment("wait")?;
        let notices = self.scene.style.like_steam || self.scene.style.like_xbox;
        let is_new = lock(&self.scene.last_sign_in).is_some_and(|at| at > job.started);
        Ok(self.known().filter(|_| notices && is_new))
    }

    fn confirm(&mut self, target: &Account, _job: &Job<'_>) -> Result<Confirmation> {
        self.scene.moment("confirm")?;
        self.scene.pc.sleep(Duration::from_secs(5));
        Ok(match self.scene.state() {
            state if state == target.id || self.scene.style.own_ids => Confirmation::Confirmed,
            _ if self.scene.style.like_steam => Confirmation::Refused,
            _ => Confirmation::NotConfirmed,
        })
    }

    fn finish(&mut self, settled: bool) -> Result<()> {
        self.scene
            .moment(if settled { "finish" } else { "finish later" })
    }

    fn used_since(&self, note: &Note) -> Result<bool> {
        if self.is_open()? {
            return Ok(true);
        }
        for name in FILES {
            if let Ok(about) = fs::metadata(self.file(name))
                && system(about.modified())? > SystemTime::from(note.started)
            {
                return Ok(true);
            }
        }
        let now = self.before()?["User"].clone();
        let new = note.target.as_ref().map(|target| target.id.clone());
        let expected = [note.before["User"].clone(), new];
        Ok(!self.scene.style.own_ids && !expected.contains(&now))
    }

    fn forget(&mut self, account: &Account) -> Result<Forgotten> {
        self.scene.moment("forget")?;
        if self.scene.style.like_steam && self.is_open()? {
            return Ok(Forgotten::WhenClosed);
        }
        self.vault.remove(KEY, &account.file)?;
        Ok(Forgotten::Gone)
    }
}

/// A launcher of another Windows user.
pub fn open_for_other_user(scene: &Scene) {
    scene.pc.run(Running {
        owner: Owner::OtherUser,
        ..Running::new(scene.launcher().join(PROGRAM))
    });
}
