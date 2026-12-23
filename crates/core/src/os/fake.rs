//! A stand-in for the system in tests. Programs, the registry, services, credentials, Store
//! packages and servers exist only in memory. The clock moves only when somebody waits or a test
//! moves it. The user's folders are below the folder that the test gives.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use time::macros::datetime;
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

use super::*;
use crate::error::{Error, Problem};

/// The time zone of the made-up PC. It is not UTC, so that a mix-up of both shows.
pub const LOCAL_OFFSET: UtcOffset = time::macros::offset!(+3);

/// What a program does when it is asked to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    After(Duration),
    /// It has to be ended.
    Ignores,
    /// It runs on even then.
    Never,
}

/// A program that is running already.
#[derive(Debug, Clone)]
pub struct Running {
    pub file: PathBuf,
    pub parent: u32,
    pub owner: Owner,
    pub window: Option<String>,
    pub elevated: bool,
    /// Family name of its Store package.
    pub package: Option<String>,
    pub closing: Closing,
}

impl Running {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self {
            file: file.into(),
            parent: 0,
            owner: Owner::User,
            window: None,
            elevated: false,
            package: None,
            closing: Closing::After(Duration::ZERO),
        }
    }

    fn name(&self) -> String {
        self.file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// The calls that change something. A test can step in before each of them, see [`Fake::before`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Programs,
    Close,
    Start,
    SetValue,
    DeleteValue,
    DeleteKey,
    StopService,
    StartService,
    WriteCredential,
    DeleteCredential,
    Protect,
    Unprotect,
    OpenPackage,
    RestartAsAdministrator,
    /// A download that was allowed.
    Get,
}

/// What has changed on the made-up PC. Windows and the launchers react to it, see [`Fake::on`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// The name of a registry value that was written or deleted.
    Value(String),
    /// The name of a service that was asked to stop.
    ServiceStopped(String),
    /// The name of a service that was asked to start.
    ServiceStarted(String),
    /// The family name of a Store package whose app was opened.
    PackageOpened(String),
}

type Hook = Arc<Mutex<dyn FnMut(&Fake) -> Result<()> + Send>>;
type Reaction = Arc<dyn Fn(&Fake) + Send + Sync>;
type Event = Box<dyn FnOnce(&Fake) + Send>;

pub struct Fake {
    root: PathBuf,
    state: Mutex<State>,
}

struct State {
    now: OffsetDateTime,
    later: Vec<(OffsetDateTime, Event)>,
    before: Vec<(Call, Hook)>,
    on_start: Vec<(String, Hook)>,
    on: Vec<(Changed, Reaction)>,
    next_id: u32,
    running: BTreeMap<u32, Running>,
    started: Vec<Start>,
    registry: BTreeMap<(Hive, String), RegistryKey>,
    services: BTreeMap<String, ServiceState>,
    credentials: Vec<Credential>,
    /// Changes when Windows is reinstalled. What was protected before cannot be opened then.
    protection: u8,
    packages: BTreeMap<String, PathBuf>,
    screen: Screen,
    idle_for: Duration,
    elevated: bool,
    can_elevate: bool,
    /// Whether another copy of the app holds the lock for jobs.
    job_runs_elsewhere: bool,
    job_runs: Arc<AtomicBool>,
    online: bool,
    free_space: u64,
    variables: BTreeMap<String, String>,
    answers: BTreeMap<String, Vec<u8>>,
    asked: Vec<String>,
}

#[derive(Clone)]
struct RegistryKey {
    path: String,
    values: Vec<(String, Value)>,
}

impl Fake {
    /// The folders of the made-up user are below `root`. They are not created.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            state: Mutex::new(State {
                now: datetime!(2026-12-22 06:00 UTC),
                later: Vec::new(),
                before: Vec::new(),
                on_start: Vec::new(),
                on: Vec::new(),
                next_id: 1000,
                running: BTreeMap::new(),
                started: Vec::new(),
                registry: BTreeMap::new(),
                services: BTreeMap::new(),
                credentials: Vec::new(),
                protection: 0x5a,
                packages: BTreeMap::new(),
                screen: Screen::Normal,
                idle_for: Duration::ZERO,
                elevated: false,
                can_elevate: true,
                job_runs_elsewhere: false,
                job_runs: Arc::default(),
                online: true,
                free_space: 100 << 30,
                variables: BTreeMap::new(),
                answers: BTreeMap::new(),
                asked: Vec::new(),
            }),
        }
    }

    /// The same PC with its folders below another root, as if everything had stopped at this moment.
    /// The copy has none of the steps and events that the test has set up. The test copies the files.
    pub fn copy_to(&self, root: impl Into<PathBuf>) -> Self {
        let copy = Self::new(root);
        let old = self.state();
        let moved = |path: &Path| match path.strip_prefix(&self.root) {
            Ok(below) => copy.root.join(below),
            Err(_) => path.into(),
        };
        let mut new = copy.state();
        new.now = old.now;
        new.next_id = old.next_id;
        new.running = old.running.clone();
        for program in new.running.values_mut() {
            program.file = moved(&program.file);
        }
        new.registry = old.registry.clone();
        new.services = old.services.clone();
        new.credentials = old.credentials.clone();
        new.protection = old.protection;
        new.packages = old.packages.clone();
        for folder in new.packages.values_mut() {
            *folder = moved(folder);
        }
        new.elevated = old.elevated;
        new.can_elevate = old.can_elevate;
        new.free_space = old.free_space;
        new.variables = old.variables.clone();
        drop(new);
        copy
    }

    /// A test that crashes a job on purpose goes on with the same system afterwards.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    // What a test sets up

    /// Runs `step` before every call of this kind. An error makes the call fail, and a panic is a
    /// crash of the app at this point.
    pub fn before(&self, call: Call, step: impl FnMut(&Fake) -> Result<()> + Send + 'static) {
        self.state().before.push((call, Arc::new(Mutex::new(step))));
    }

    /// Makes the next calls of this kind fail with this error of the system, such as 5.
    pub fn fail(&self, call: Call, mut times: u32, code: i32) {
        self.before(call, move |_| {
            if times == 0 {
                return Ok(());
            }
            times -= 1;
            Err(system_error(code))
        });
    }

    /// Runs `step` each time a program with this name has started, for what a launcher does then.
    pub fn on_start(
        &self,
        name: impl Into<String>,
        step: impl FnMut(&Fake) -> Result<()> + Send + 'static,
    ) {
        self.state()
            .on_start
            .push((name.into(), Arc::new(Mutex::new(step))));
    }

    /// Runs `step` each time after this has changed, for what Windows or a launcher does then. What
    /// the step itself changes counts as well, so it must not go on forever.
    pub fn on(&self, changed: Changed, step: impl Fn(&Fake) + Send + Sync + 'static) {
        self.state().on.push((changed, Arc::new(step)));
    }

    /// Runs `event` as soon as this much time has passed.
    pub fn after(&self, time: Duration, event: impl FnOnce(&Fake) + Send + 'static) {
        let mut state = self.state();
        let at = state.now + time;
        state.later.push((at, Box::new(event)));
    }

    /// Lets time pass, with everything that happens in it.
    pub fn pass(&self, time: Duration) {
        let end = self.state().now + time;
        loop {
            let mut state = self.state();
            let next = (0..state.later.len())
                .filter(|&i| state.later[i].0 <= end)
                .min_by_key(|&i| state.later[i].0);
            let Some(next) = next else {
                state.now = end;
                return;
            };
            let (at, event) = state.later.remove(next);
            state.now = state.now.max(at);
            drop(state);
            event(self);
        }
    }

    pub fn run(&self, program: Running) -> u32 {
        let mut state = self.state();
        state.next_id += 4;
        let id = state.next_id;
        state.running.insert(id, program);
        id
    }

    /// Ends every program with this name, as if the user had closed it.
    pub fn end(&self, name: &str) {
        self.state()
            .running
            .retain(|_, p| !p.name().eq_ignore_ascii_case(name));
    }

    pub fn set_service(&self, name: &str, service: ServiceState) {
        self.state().services.insert(name.to_lowercase(), service);
    }

    pub fn install_package(&self, family: &str, folder: impl Into<PathBuf>) {
        self.state().packages.insert(family.into(), folder.into());
    }

    pub fn remove_package(&self, family: &str) {
        self.state().packages.remove(family);
    }

    pub fn set_screen(&self, screen: Screen, idle_for: Duration) {
        let mut state = self.state();
        state.screen = screen;
        state.idle_for = idle_for;
    }

    pub fn set_rights(&self, elevated: bool, can_elevate: bool) {
        let mut state = self.state();
        state.elevated = elevated;
        state.can_elevate = can_elevate;
    }

    pub fn set_job_elsewhere(&self, runs: bool) {
        self.state().job_runs_elsewhere = runs;
    }

    pub fn set_online(&self, online: bool) {
        self.state().online = online;
    }

    pub fn set_free_space(&self, bytes: u64) {
        self.state().free_space = bytes;
    }

    pub fn set_variable(&self, name: &str, value: impl Into<String>) {
        self.state()
            .variables
            .insert(name.to_uppercase(), value.into());
    }

    pub fn reinstall_windows(&self) {
        self.state().protection ^= 0xff;
    }

    /// The answer of a server, or of a program on this PC with an address like
    /// `https://127.0.0.1:1234/path`.
    pub fn answer(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.state().answers.insert(url.into(), body.into());
    }

    // What a test looks at

    pub fn is_running(&self, name: &str) -> bool {
        self.state()
            .running
            .values()
            .any(|p| p.name().eq_ignore_ascii_case(name))
    }

    /// Every program that was started, in order.
    pub fn started(&self) -> Vec<Start> {
        self.state().started.clone()
    }

    /// Every address that was asked for, in order.
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    /// All values of the registry, to compare the state before and after a switch.
    pub fn registry(&self) -> Vec<(Key, String, Value)> {
        let state = self.state();
        let mut all = Vec::new();
        for ((hive, _), key) in &state.registry {
            let mut values = key.values.clone();
            values.sort_by_key(|(name, _)| name.to_lowercase());
            for (name, value) in values {
                all.push((Key::new(*hive, key.path.clone()), name, value));
            }
        }
        all
    }

    /// All credentials, to compare the state before and after a switch.
    pub fn all_credentials(&self) -> Vec<Credential> {
        let mut all = self.state().credentials.clone();
        all.sort_by(|a, b| a.target.cmp(&b.target));
        all
    }

    /// The running programs with their owners, and all services with their states.
    pub fn programs_and_services(&self) -> Vec<String> {
        let state = self.state();
        let programs = state.running.values();
        let programs = programs.map(|p| format!("{:?} {:?}", p.file.file_name(), p.owner));
        let services = state.services.iter();
        let services = services.map(|(name, state)| format!("{name} {state:?}"));
        let mut all: Vec<_> = programs.chain(services).collect();
        all.sort();
        all
    }

    // What the calls share

    fn step_in(&self, call: Call) -> Result<()> {
        let steps: Vec<Hook> = {
            let state = self.state();
            let fitting = state.before.iter().filter(|(c, _)| *c == call);
            fitting.map(|(_, step)| step.clone()).collect()
        };
        run_steps(self, steps)
    }

    fn has_changed(&self, changed: &Changed) {
        let steps: Vec<Reaction> = {
            let state = self.state();
            let fitting = state.on.iter().filter(|(c, _)| c == changed);
            fitting.map(|(_, step)| step.clone()).collect()
        };
        for step in steps {
            step(self);
        }
    }

    /// The running programs that `close` means, without those of other Windows users.
    fn targets(&self, close: &Close) -> Vec<(u32, Running)> {
        let state = self.state();
        let ours = |id: u32, p: &Running| {
            let program = p.describe(id);
            p.owner != Owner::OtherUser
                && belongs_to(&program, &close.names, &close.folder, || {
                    Some(p.file.clone())
                })
        };
        let found = state.running.iter().filter(|(id, p)| ours(**id, p));
        found.map(|(id, p)| (*id, p.clone())).collect()
    }

    /// Takes programs away together with everything that they have started.
    /// Launchers end together with everything that they have started, and Store packages do not.
    fn remove(&self, ids: &[u32], with_children: bool) {
        let mut state = self.state();
        let mut gone = ids.to_vec();
        while let Some(id) = gone.pop() {
            state.running.remove(&id);
            if !with_children {
                continue;
            }
            let children = state.running.iter().filter(|(_, p)| p.parent == id);
            gone.extend(children.map(|(id, _)| *id).collect::<Vec<_>>());
        }
    }
}

fn run_steps(fake: &Fake, steps: Vec<Hook>) -> Result<()> {
    for step in steps {
        let mut step = step.lock().unwrap_or_else(|e| e.into_inner());
        step(fake)?;
    }
    Ok(())
}

fn system_error(code: i32) -> Error {
    Error::System {
        tried: "made-up error".into(),
        source: io::Error::from_raw_os_error(code),
    }
}

fn missing(what: &str) -> Error {
    Error::System {
        tried: what.into(),
        source: io::ErrorKind::NotFound.into(),
    }
}

impl Running {
    fn describe(&self, id: u32) -> Program {
        Program {
            id,
            parent: self.parent,
            name: self.name(),
            owner: self.owner,
        }
    }
}

impl Programs for Fake {
    fn programs(&self) -> Result<Vec<Program>> {
        self.step_in(Call::Programs)?;
        let state = self.state();
        Ok(state
            .running
            .iter()
            .map(|(id, p)| p.describe(*id))
            .collect())
    }

    fn program_file(&self, id: u32) -> Option<PathBuf> {
        self.state().running.get(&id).map(|p| p.file.clone())
    }

    fn window_title(&self, id: u32) -> Option<String> {
        self.state().running.get(&id)?.window.clone()
    }

    fn needs_administrator_to_end(&self, id: u32) -> bool {
        let state = self.state();
        let needs = |p: &Running| p.elevated || p.owner == Owner::System;
        !state.elevated && state.running.get(&id).is_some_and(needs)
    }

    fn close(&self, close: &Close) -> Result<()> {
        self.step_in(Call::Close)?;
        let targets = self.targets(close);
        if targets.is_empty() {
            return Ok(());
        }
        // Services end by themselves after their launcher, or not at all.
        let ours: Vec<_> = targets
            .into_iter()
            .filter(|(_, p)| p.owner == Owner::User)
            .collect();
        self.check_rights(&ours)?;
        let patience = match &close.method {
            CloseMethod::End => Duration::ZERO,
            CloseMethod::Ask { .. } => Duration::from_secs(5),
            CloseMethod::AltF4 { open } => {
                self.state().started.push(open.clone());
                Duration::from_secs(35)
            }
        };
        self.end_all(ours, patience, true)
    }

    fn start(&self, start: &Start) -> Result<()> {
        self.step_in(Call::Start)?;
        if !start.program.is_file() {
            return Err(missing("start a program"));
        }
        let program = Running::new(&start.program);
        let name = program.name();
        self.state().started.push(start.clone());
        self.run(program);
        let steps: Vec<Hook> = {
            let state = self.state();
            let fitting = state
                .on_start
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(&name));
            fitting.map(|(_, step)| step.clone()).collect()
        };
        run_steps(self, steps)
    }
}

impl Fake {
    fn check_rights(&self, ours: &[(u32, Running)]) -> Result<()> {
        let mut ids = ours.iter().map(|(id, _)| *id);
        if ids.any(|id| self.needs_administrator_to_end(id)) {
            return Err(Problem::RunsAsAdministrator.into());
        }
        Ok(())
    }

    /// Gives these programs so much time to close, and then ends them.
    fn end_all(
        &self,
        ours: Vec<(u32, Running)>,
        patience: Duration,
        with_children: bool,
    ) -> Result<()> {
        let closes = |p: &Running| match p.closing {
            Closing::After(time) if time <= patience => Some(time),
            _ => None,
        };
        let slowest = ours.iter().map(|(_, p)| closes(p).unwrap_or(patience));
        self.pass(slowest.max().unwrap_or_default());

        let (stubborn, gone): (Vec<_>, Vec<_>) = ours
            .into_iter()
            .partition(|(_, p)| p.closing == Closing::Never);
        let gone: Vec<_> = gone.iter().map(|(id, _)| *id).collect();
        self.remove(&gone, with_children);
        if stubborn.is_empty() {
            return Ok(());
        }
        self.pass(Duration::from_secs(5));
        Err(Problem::did_not_close(stubborn.iter().map(|(_, p)| p.name())).into())
    }
}

fn place(key: &Key) -> (Hive, String) {
    (key.hive, key.path.trim_matches('\\').to_lowercase())
}

impl Registry for Fake {
    fn value(&self, key: &Key, name: &str) -> Result<Option<Value>> {
        let values = self.values(key)?.unwrap_or_default();
        let found = values.into_iter().find(|(n, _)| same(n, name));
        Ok(found.map(|(_, value)| value))
    }

    fn values(&self, key: &Key) -> Result<Option<Vec<(String, Value)>>> {
        let state = self.state();
        Ok(state.registry.get(&place(key)).map(|k| k.values.clone()))
    }

    fn keys_below(&self, key: &Key) -> Result<Vec<String>> {
        let (hive, path) = place(key);
        let state = self.state();
        let mut names = Vec::new();
        for ((_, below), found) in state.registry.iter().filter(|((h, _), _)| *h == hive) {
            let Some(rest) = below.strip_prefix(&format!("{path}\\")) else {
                continue;
            };
            if !rest.contains('\\') {
                names.push(found.path.rsplit('\\').next().unwrap_or_default().into());
            }
        }
        Ok(names)
    }

    fn set_value(&self, key: &Key, name: &str, value: &Value) -> Result<()> {
        self.step_in(Call::SetValue)?;
        let mut state = self.state();
        let path = key.path.trim_matches('\\');
        // Windows creates every key on the way too.
        let ends = path.match_indices('\\').map(|(i, _)| i).chain([path.len()]);
        for end in ends {
            let part = &path[..end];
            state
                .registry
                .entry((key.hive, part.to_lowercase()))
                .or_insert_with(|| RegistryKey {
                    path: part.into(),
                    values: Vec::new(),
                });
        }
        let values = &mut state
            .registry
            .get_mut(&place(key))
            .expect("the key was just created")
            .values;
        match values.iter_mut().find(|(n, _)| same(n, name)) {
            Some((_, old)) => *old = value.clone(),
            None => values.push((name.into(), value.clone())),
        }
        drop(state);
        self.has_changed(&Changed::Value(name.into()));
        Ok(())
    }

    fn delete_value(&self, key: &Key, name: &str) -> Result<()> {
        self.step_in(Call::DeleteValue)?;
        if let Some(key) = self.state().registry.get_mut(&place(key)) {
            key.values.retain(|(n, _)| !same(n, name));
        }
        self.has_changed(&Changed::Value(name.into()));
        Ok(())
    }

    fn delete_key(&self, key: &Key) -> Result<()> {
        self.step_in(Call::DeleteKey)?;
        let (hive, path) = place(key);
        let below = format!("{path}\\");
        self.state()
            .registry
            .retain(|(h, p), _| *h != hive || (*p != path && !p.starts_with(&below)));
        Ok(())
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Services for Fake {
    fn service(&self, name: &str) -> Result<ServiceState> {
        let state = self.state();
        let known = state.services.get(&name.to_lowercase());
        Ok(known.copied().unwrap_or(ServiceState::Missing))
    }

    fn stop_service(&self, name: &str) -> Result<()> {
        self.step_in(Call::StopService)?;
        if self.service(name)? == ServiceState::Missing {
            return Err(missing("stop a service"));
        }
        self.set_service(name, ServiceState::Stopped);
        self.has_changed(&Changed::ServiceStopped(name.into()));
        Ok(())
    }

    fn start_service(&self, name: &str) -> Result<()> {
        self.step_in(Call::StartService)?;
        if self.service(name)? == ServiceState::Missing {
            return Err(missing("start a service"));
        }
        self.set_service(name, ServiceState::Running);
        self.has_changed(&Changed::ServiceStarted(name.into()));
        Ok(())
    }
}

impl Credentials for Fake {
    fn credentials(&self, target: &str) -> Result<Vec<Credential>> {
        let older = format!("LegacyGeneric:target={target}");
        let state = self.state();
        let fitting = state
            .credentials
            .iter()
            .filter(|c| same(&c.target, target) || same(&c.target, &older));
        Ok(fitting.cloned().collect())
    }

    fn write_credential(&self, credential: &Credential) -> Result<()> {
        self.step_in(Call::WriteCredential)?;
        let mut state = self.state();
        state
            .credentials
            .retain(|c| !same(&c.target, &credential.target));
        state.credentials.push(credential.clone());
        Ok(())
    }

    fn delete_credential(&self, target: &str) -> Result<()> {
        self.step_in(Call::DeleteCredential)?;
        self.state()
            .credentials
            .retain(|c| !same(&c.target, target));
        Ok(())
    }
}

const PROTECTED: &[u8] = b"protected:";

impl Protection for Fake {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        self.step_in(Call::Protect)?;
        let key = self.state().protection;
        let hidden = plain.iter().map(|b| b ^ key);
        Ok(PROTECTED
            .iter()
            .copied()
            .chain([key])
            .chain(hidden)
            .collect())
    }

    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>> {
        self.step_in(Call::Unprotect)?;
        let key = self.state().protection;
        match protected.strip_prefix(PROTECTED) {
            Some([first, hidden @ ..]) if *first == key => {
                Ok(hidden.iter().map(|b| b ^ key).collect())
            }
            _ => Err(Error::unexpected("this Windows user cannot open the data")),
        }
    }
}

/// The program of a Store package has the name of the package here.
fn package_program(family: &str) -> String {
    format!("{}.exe", family.split('_').next().unwrap_or(family))
}

impl Packages for Fake {
    fn package_folder(&self, family: &str) -> Option<PathBuf> {
        self.state().packages.get(family).cloned()
    }

    fn package_of(&self, program: u32) -> Option<String> {
        self.state().running.get(&program)?.package.clone()
    }

    fn end_packages(&self, families: &[&str]) -> Result<()> {
        self.step_in(Call::Close)?;
        let ours = |p: &Running| {
            let package = p.package.as_deref();
            p.owner == Owner::User && package.is_some_and(|package| families.contains(&package))
        };
        let ours: Vec<_> = {
            let state = self.state();
            let found = state.running.iter().filter(|(_, p)| ours(p));
            found.map(|(id, p)| (*id, p.clone())).collect()
        };
        self.check_rights(&ours)?;
        self.end_all(ours, Duration::ZERO, false)
    }

    fn open_package(&self, family: &str) -> Result<()> {
        self.step_in(Call::OpenPackage)?;
        let folder = self
            .package_folder(family)
            .ok_or_else(|| missing("open a Store package"))?;
        self.run(Running {
            package: Some(family.into()),
            ..Running::new(folder.join(package_program(family)))
        });
        self.has_changed(&Changed::PackageOpened(family.into()));
        Ok(())
    }
}

/// Gives the lock back when it is dropped.
struct Lock(Arc<AtomicBool>);

impl JobGuard for Lock {}

impl Drop for Lock {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Session for Fake {
    fn screen(&self) -> Screen {
        self.state().screen
    }

    fn idle_for(&self) -> Duration {
        self.state().idle_for
    }

    fn user_id(&self) -> Result<String> {
        Ok("S-1-5-21-1-1-1-1001".into())
    }

    fn is_elevated(&self) -> bool {
        self.state().elevated
    }

    fn can_elevate(&self) -> bool {
        self.state().can_elevate
    }

    fn restart_as_administrator(&self, _args: &[String]) -> Result<()> {
        self.step_in(Call::RestartAsAdministrator)?;
        if self.can_elevate() {
            Ok(())
        } else {
            Err(Problem::NotAnAdministrator.into())
        }
    }

    fn begin_job(&self) -> Result<Option<Box<dyn JobGuard>>> {
        let state = self.state();
        if state.job_runs_elsewhere || state.job_runs.swap(true, Ordering::SeqCst) {
            return Ok(None);
        }
        Ok(Some(Box::new(Lock(state.job_runs.clone()))))
    }
}

impl Folders for Fake {
    fn folder(&self, folder: Folder) -> Option<PathBuf> {
        let below = match folder {
            Folder::Home => "Users/test",
            Folder::Roaming => "Users/test/AppData/Roaming",
            Folder::Local => "Users/test/AppData/Local",
            Folder::ProgramData => "ProgramData",
            Folder::ProgramFiles => "Program Files",
            Folder::ProgramFilesX86 => "Program Files (x86)",
            Folder::Documents => "Users/test/Documents",
            Folder::Desktop => "Users/test/Desktop",
            Folder::PublicDesktop => "Users/Public/Desktop",
            Folder::StartMenu => "Users/test/AppData/Roaming/Microsoft/Windows/Start Menu",
            Folder::CommonStartMenu => "ProgramData/Microsoft/Windows/Start Menu",
        };
        Some(below.split('/').fold(self.root.clone(), |p, n| p.join(n)))
    }

    fn variable(&self, name: &str) -> Option<String> {
        let name = name.to_uppercase();
        if let Some(value) = self.state().variables.get(&name) {
            return Some(value.clone());
        }
        let folder = match name.as_str() {
            "USERPROFILE" => Folder::Home,
            "APPDATA" => Folder::Roaming,
            "LOCALAPPDATA" => Folder::Local,
            "PROGRAMDATA" => Folder::ProgramData,
            "PROGRAMFILES" => Folder::ProgramFiles,
            "PROGRAMFILES(X86)" => Folder::ProgramFilesX86,
            _ => return None,
        };
        Some(self.folder(folder)?.to_string_lossy().into_owned())
    }

    fn free_space(&self, _path: &Path) -> Result<u64> {
        Ok(self.state().free_space)
    }
}

impl Fake {
    fn answer_to(&self, url: String) -> Result<Vec<u8>> {
        let mut state = self.state();
        let answer = state.answers.get(&url).cloned();
        state.asked.push(url);
        answer.ok_or_else(|| missing("ask a server"))
    }
}

impl Network for Fake {
    fn is_online(&self) -> bool {
        self.state().online
    }

    fn get(&self, request: &Request<'_>) -> Result<Vec<u8>> {
        let host = request
            .url
            .strip_prefix("https://")
            .map(|rest| rest.split('/').next().unwrap_or_default())
            .ok_or_else(|| Error::unexpected("the address does not begin with https"))?;
        let allowed = |pattern: &&str| match pattern.strip_prefix('*') {
            Some(end) => host.len() > end.len() && host.ends_with(end),
            None => host == *pattern,
        };
        if !request.hosts.iter().any(allowed) {
            return Err(Error::unexpected("this server is not allowed"));
        }
        self.step_in(Call::Get)?;
        let body = self.answer_to(request.url.into())?;
        if body.len() as u64 > request.max_bytes {
            return Err(Error::unexpected("the answer is too long"));
        }
        Ok(body)
    }

    fn get_local(
        &self,
        port: u16,
        path: &str,
        _user: &str,
        _password: &str,
        _max_time: Duration,
    ) -> Result<Vec<u8>> {
        self.answer_to(format!("https://127.0.0.1:{port}{path}"))
    }
}

impl Clock for Fake {
    fn now(&self) -> OffsetDateTime {
        self.state().now
    }

    fn local_to_utc(&self, local: PrimitiveDateTime) -> OffsetDateTime {
        local.assume_offset(LOCAL_OFFSET).to_offset(UtcOffset::UTC)
    }

    fn utc_to_local(&self, utc: OffsetDateTime) -> PrimitiveDateTime {
        let local = utc.to_offset(LOCAL_OFFSET);
        PrimitiveDateTime::new(local.date(), local.time())
    }

    fn sleep(&self, time: Duration) {
        self.pass(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Cause;

    const SECOND: Duration = Duration::from_secs(1);

    fn steam(folder: &Path) -> Close {
        Close {
            names: vec!["steam.exe".into(), "steamwebhelper.exe".into()],
            folder: folder.into(),
            method: CloseMethod::Ask { quit: None },
        }
    }

    #[test]
    fn a_closed_launcher_takes_its_children_with_it() {
        let fake = Fake::new("/pc");
        let id = fake.run(Running {
            closing: Closing::After(2 * SECOND),
            ..Running::new("/steam/steam.exe")
        });
        fake.run(Running {
            parent: id,
            ..Running::new("/games/game.exe")
        });
        fake.run(Running::new("/other/other.exe"));
        let start = fake.now();
        fake.close(&steam(Path::new("/steam"))).unwrap();
        assert_eq!(fake.now() - start, 2 * SECOND);
        assert!(!fake.is_running("game.exe"));
        assert!(fake.is_running("other.exe"));
    }

    #[test]
    fn a_launcher_can_refuse_to_close() {
        let fake = Fake::new("/pc");
        fake.run(Running {
            closing: Closing::Never,
            ..Running::new("/steam/steam.exe")
        });
        let start = fake.now();
        let error = fake.close(&steam(Path::new("/steam"))).unwrap_err();
        let names = vec!["steam.exe".to_owned()];
        assert!(matches!(error, Error::Problem(Problem::DidNotClose(n)) if n == names));
        assert_eq!(fake.now() - start, 10 * SECOND);
        assert!(fake.is_running("steam.exe"));
    }

    #[test]
    fn programs_of_an_administrator_and_of_another_user_are_not_closed() {
        let fake = Fake::new("/pc");
        fake.run(Running {
            owner: Owner::OtherUser,
            ..Running::new("/steam/steam.exe")
        });
        fake.close(&steam(Path::new("/steam"))).unwrap();
        assert!(fake.is_running("steam.exe"));

        fake.run(Running {
            elevated: true,
            ..Running::new("/steam/steamwebhelper.exe")
        });
        let error = fake.close(&steam(Path::new("/steam"))).unwrap_err();
        assert!(matches!(
            error,
            Error::Problem(Problem::RunsAsAdministrator)
        ));
        fake.set_rights(true, true);
        fake.close(&steam(Path::new("/steam"))).unwrap();
        assert!(!fake.is_running("steamwebhelper.exe"));
    }

    #[test]
    fn a_started_program_runs_and_does_what_the_test_says() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("steam.exe");
        let fake = Fake::new(folder.path());
        let start = Start {
            program: program.clone(),
            args: vec!["-silent".into()],
            hidden: false,
        };
        assert_eq!(
            fake.start(&start).unwrap_err().cause(),
            Some(crate::error::Cause::NotFound)
        );
        std::fs::write(&program, "").unwrap();
        let key = Key::new(Hive::CurrentUser, r"Software\Valve\Steam");
        let theirs = key.clone();
        fake.on_start("steam.exe", move |fake| {
            fake.set_value(&theirs, "RunningAppID", &Value::Dword(0))
        });
        fake.start(&start).unwrap();
        assert!(fake.is_running("Steam.exe"));
        assert_eq!(fake.started(), [start]);
        assert_eq!(
            fake.value(&key, "runningappid").unwrap(),
            Some(Value::Dword(0))
        );
    }

    #[test]
    fn events_happen_in_order_while_time_passes() {
        let fake = Fake::new("/pc");
        let start = fake.now();
        fake.after(3 * SECOND, |fake| {
            fake.run(Running::new("/b.exe"));
        });
        fake.after(SECOND, |fake| {
            fake.run(Running::new("/a.exe"));
            fake.after(SECOND, |fake| fake.end("a.exe"));
        });
        fake.sleep(SECOND);
        assert!(fake.is_running("a.exe"));
        fake.sleep(SECOND);
        assert!(!fake.is_running("a.exe"));
        assert!(!fake.is_running("b.exe"));
        fake.sleep(5 * SECOND);
        assert!(fake.is_running("b.exe"));
        assert_eq!(fake.now() - start, 7 * SECOND);
    }

    #[test]
    fn the_registry_ignores_the_case_and_keeps_the_names() {
        let fake = Fake::new("/pc");
        let key = Key::new(Hive::CurrentUser, r"Software\Valve\Steam");
        let text = |t: &str| Value::Text(t.into());
        fake.set_value(&key, "AutoLoginUser", &text("a")).unwrap();
        let again = Key::new(Hive::CurrentUser, r"SOFTWARE\valve\steam");
        fake.set_value(&again, "autologinuser", &text("b")).unwrap();
        assert_eq!(
            fake.values(&key).unwrap(),
            Some(vec![("AutoLoginUser".into(), text("b"))])
        );
        let above = Key::new(Hive::CurrentUser, "software");
        assert_eq!(fake.keys_below(&above).unwrap(), ["Valve"]);
        fake.delete_value(&key, "AUTOLOGINUSER").unwrap();
        assert_eq!(fake.values(&key).unwrap(), Some(vec![]));
        fake.delete_key(&Key::new(Hive::CurrentUser, r"Software\Valve"))
            .unwrap();
        assert_eq!(fake.values(&key).unwrap(), None);
        assert_eq!(fake.values(&above).unwrap(), Some(vec![]));
    }

    #[test]
    fn a_call_can_fail_a_few_times() {
        let fake = Fake::new("/pc");
        let key = Key::new(Hive::CurrentUser, "Software");
        fake.fail(Call::SetValue, 2, 5);
        for _ in 0..2 {
            let error = fake.set_value(&key, "a", &Value::Dword(1)).unwrap_err();
            assert_eq!(error.os_code(), Some(5));
        }
        fake.set_value(&key, "a", &Value::Dword(1)).unwrap();
    }

    #[test]
    fn protected_data_is_lost_with_a_new_windows() {
        let fake = Fake::new("/pc");
        let protected = fake.protect(b"secret").unwrap();
        assert!(!protected.windows(6).any(|w| w == b"secret"));
        assert_eq!(fake.unprotect(&protected).unwrap(), b"secret");
        fake.reinstall_windows();
        assert!(fake.unprotect(&protected).is_err());
    }

    #[test]
    fn a_credential_is_found_under_both_forms_of_its_name() {
        let fake = Fake::new("/pc");
        let credential = |target: &str| Credential {
            target: target.into(),
            user: String::new(),
            alias: String::new(),
            comment: String::new(),
            persist: 2,
            secret: vec![1],
        };
        fake.write_credential(&credential("Launcher")).unwrap();
        fake.write_credential(&credential("LegacyGeneric:target=Launcher"))
            .unwrap();
        assert_eq!(fake.credentials("launcher").unwrap().len(), 2);
        fake.delete_credential("Launcher").unwrap();
        assert_eq!(fake.credentials("launcher").unwrap().len(), 1);
    }

    #[test]
    fn only_named_servers_answer_and_only_over_https() {
        let fake = Fake::new("/pc");
        let request = |url| Request {
            url,
            hosts: &["cdn.example.com", "*.example.org"],
            max_bytes: 4,
            max_time: SECOND,
        };
        fake.answer("https://cdn.example.com/a", "body");
        fake.answer("https://b.c.example.org/a", "body");
        fake.answer("https://cdn.example.com/long", "body!");
        fake.answer("https://example.org/a", "body");
        assert_eq!(
            fake.get(&request("https://cdn.example.com/a")).unwrap(),
            b"body"
        );
        assert!(fake.get(&request("https://b.c.example.org/a")).is_ok());
        for refused in [
            "http://cdn.example.com/a",
            "https://example.org/a",
            "https://cdn.example.com.evil.example/a",
            "https://cdn.example.com/long",
            "https://cdn.example.com/missing",
        ] {
            assert!(fake.get(&request(refused)).is_err(), "{refused}");
        }
    }

    #[test]
    fn the_local_time_is_not_utc() {
        let fake = Fake::new("/pc");
        assert_eq!(
            fake.local_to_utc(datetime!(2026-08-01 18:00:05)),
            datetime!(2026-08-01 15:00:05 UTC)
        );
        assert_eq!(
            fake.utc_to_local(datetime!(2026-08-01 22:30 UTC)),
            datetime!(2026-08-02 01:30)
        );
    }

    #[test]
    fn only_one_job_runs_at_a_time() {
        let fake = Fake::new("/pc");
        let first = fake.begin_job().unwrap();
        assert!(first.is_some());
        assert!(fake.begin_job().unwrap().is_none());
        drop(first);
        assert!(fake.begin_job().unwrap().is_some());
    }

    #[test]
    fn a_copy_of_the_pc_goes_its_own_way() {
        let fake = Fake::new("/pc");
        let key = Key::new(Hive::CurrentUser, "Software");
        fake.set_value(&key, "a", &Value::Dword(1)).unwrap();
        fake.run(Running::new("/pc/launcher/launcher.exe"));
        fake.before(Call::SetValue, |_| panic!("only on the first PC"));
        let copy = fake.copy_to("/copy");
        copy.set_value(&key, "a", &Value::Dword(2)).unwrap();
        assert_eq!(fake.value(&key, "a").unwrap(), Some(Value::Dword(1)));
        let program = &copy.programs().unwrap()[0];
        assert_eq!(
            copy.program_file(program.id).unwrap(),
            Path::new("/copy/launcher/launcher.exe")
        );
    }

    #[test]
    fn a_launcher_that_runs_for_another_user_is_found() {
        let fake = Fake::new("/pc");
        fake.run(Running {
            owner: Owner::OtherUser,
            ..Running::new("/steam/steam.exe")
        });
        fake.run(Running::new("/other/other.exe"));
        let found = running(&fake, &["Steam.exe".into()], Path::new("/steam")).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].owner, Owner::OtherUser);
    }

    #[test]
    fn folders_and_variables_fit_together() {
        let fake = Fake::new("/pc");
        let local = fake.folder(Folder::Local).unwrap();
        assert!(local.starts_with(fake.folder(Folder::Home).unwrap()));
        assert_eq!(
            fake.variable("LocalAppData").as_deref(),
            Some(&*local.to_string_lossy())
        );
        assert_eq!(fake.variable("SystemRoot"), None);
        fake.set_variable("SystemRoot", r"C:\Windows");
        assert_eq!(fake.variable("systemroot").as_deref(), Some(r"C:\Windows"));
    }

    #[test]
    fn a_service_stops_and_starts_only_if_it_exists() {
        let fake = Fake::new("/unused");
        fake.set_service("GamingServices", ServiceState::Running);
        fake.stop_service("gamingservices").unwrap();
        assert_eq!(
            fake.service("GamingServices").unwrap(),
            ServiceState::Stopped
        );
        fake.start_service("GamingServices").unwrap();
        assert_eq!(
            fake.service("GamingServices").unwrap(),
            ServiceState::Running
        );

        assert_eq!(fake.service("Other").unwrap(), ServiceState::Missing);
        for refused in [fake.stop_service("Other"), fake.start_service("Other")] {
            assert_eq!(refused.unwrap_err().cause(), Some(Cause::NotFound));
        }
    }

    #[test]
    fn an_opened_store_app_belongs_to_its_package() {
        let fake = Fake::new("/unused");
        assert!(fake.open_package("Example_1").is_err());
        fake.install_package("Example_1", "/packages/example");
        fake.open_package("Example_1").unwrap();
        let id = fake.programs().unwrap()[0].id;
        assert_eq!(fake.package_of(id).as_deref(), Some("Example_1"));
        assert_eq!(
            fake.program_file(id),
            Some(Path::new("/packages/example").join("Example.exe"))
        );
    }

    #[test]
    fn windows_reacts_after_a_change() {
        let fake = Fake::new("/unused");
        let key = Key::new(Hive::CurrentUser, "Software");
        let counter = key.clone();
        fake.on(Changed::Value("a".into()), move |fake| {
            let a = fake.value(&counter, "a").unwrap();
            fake.set_value(&counter, "seen", &a.unwrap_or(Value::Dword(0)))
                .unwrap();
        });
        fake.set_value(&key, "b", &Value::Dword(1)).unwrap();
        assert_eq!(fake.value(&key, "seen").unwrap(), None);
        fake.set_value(&key, "a", &Value::Dword(2)).unwrap();
        assert_eq!(fake.value(&key, "seen").unwrap(), Some(Value::Dword(2)));
        fake.delete_value(&key, "a").unwrap();
        assert_eq!(fake.value(&key, "seen").unwrap(), Some(Value::Dword(0)));
    }

    #[test]
    fn only_one_copy_of_the_app_holds_the_job_lock() {
        let fake = Fake::new("/unused");
        assert!(fake.begin_job().unwrap().is_some());
        fake.set_job_elsewhere(true);
        assert!(fake.begin_job().unwrap().is_none());
    }

    #[test]
    fn an_account_without_administrator_rights_cannot_get_them() {
        let fake = Fake::new("/unused");
        fake.restart_as_administrator(&[]).unwrap();
        fake.set_rights(false, false);
        assert!(matches!(
            fake.restart_as_administrator(&[]),
            Err(Error::Problem(Problem::NotAnAdministrator))
        ));
    }

    #[test]
    fn a_deleted_registry_key_takes_only_its_own_keys_with_it() {
        let fake = Fake::new("/unused");
        let key = |path: &str| Key::new(Hive::CurrentUser, path);
        let value = Value::Dword(1);
        for path in [r"Software\Game", r"Software\Game\Login", r"Software\Game2"] {
            fake.set_value(&key(path), "a", &value).unwrap();
        }
        fake.delete_key(&key(r"software\game")).unwrap();
        assert_eq!(
            fake.registry(),
            [(key(r"Software\Game2"), "a".to_string(), value)]
        );
    }
}
