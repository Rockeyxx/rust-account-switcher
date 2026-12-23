//! The real launchers and accounts. This only translates between the window and `core::jobs`. The
//! rules of a switch are all there.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

use raswitcher_core::{
    APP_NAME,
    accounts::{self, Accounts, Row},
    dates::Ago,
    error::{Error, Problem, Result},
    fsutil,
    import::{
        self,
        accounts::{Found, State, Tcno},
        pictures::SavedPicture,
    },
    jobs,
    jobs::{Jobs, Request, web_pictures::Missing},
    launcher::{Confirmation, KEYS, Known, Launcher, Picture as Stored, SignedIn},
    log::Detail,
    microsoft,
    os::{Clock, Folder, System},
    picture::{self, MAX_BYTES},
    recipe::{
        catalog::shown_name,
        install::{is_shown, show_new, successor},
    },
    settings::{self, WindowPlace},
    steam::{
        library::{self, Game},
        renew::Outcome,
    },
    switch,
    vault::random_name,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    daily::{self, Check, Shell},
    os::{
        self, Wanted, autostart,
        toast::{Toast, ToastAction},
    },
    pictures::Picture,
    update::{self, Source, Updates, Version},
    views::{self, Content, Kind, LauncherEntry, OnClose, Renewal, launcher_icon},
    worker::{
        Address, Backend, Done, Imported, Job, KnownAccount, NewLogin, Report, Stopped, Talk, Task,
        TcnoAccount, TcnoId, TcnoList, TcnoState,
    },
};

pub type Launchers = Vec<Box<dyn Launcher>>;
/// Makes all launchers that the app knows, in the order of the window. Each job and each reading has
/// its own ones, because a launcher belongs to one thread.
pub type Make =
    Box<dyn Fn(&Arc<dyn System>, &Jobs, &settings::Settings) -> Launchers + Send + Sync>;

/// The account that is signed in, but has no ID before the app has saved its login.
const WITHOUT_ID: &str = "?";
pub const STEAM: &str = "Steam";
const STORE: &str = "Microsoft Store";

/// How long the last line of an update stays before the window closes. The mockup has the same.
const LAST_LINE: Duration = Duration::from_millis(1500);

pub struct Real {
    system: Arc<dyn System>,
    jobs: Jobs,
    make: Make,
    /// This program, for Start with Windows.
    program: PathBuf,
    /// What the window shows. During a job it stays as it was before.
    content: Mutex<Content>,
    reading: Mutex<()>,
    pictures: Mutex<HashMap<PathBuf, (Stamp, Option<Picture>)>>,
    /// The account list was damaged at the start, and the user does not know it yet.
    list_lost: AtomicBool,
    /// Nothing for a build that offers no updates.
    updates: Option<Source>,
    /// Only one at a time may work in the folder of the update.
    update_folder: Mutex<()>,
    /// The pictures that could not be loaded since the start.
    failed: Mutex<HashSet<Missing>>,
    /// TcNo's folder, if the user has chosen it.
    tcno: Mutex<Option<PathBuf>>,
    /// Nothing for a copy that neither shows notifications nor changes the daily task.
    shell: Option<Box<dyn Shell>>,
    /// The daily check that goes on now.
    check: Mutex<Option<Check>>,
    /// Whether the daily task is there. Nothing before the first look.
    has_task: Mutex<Option<bool>>,
}

/// A picture is read again only if this has changed.
type Stamp = (Option<SystemTime>, u64);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The jobs of this Windows user, in the app's own folder.
pub fn jobs(system: &Arc<dyn System>) -> Result<Jobs> {
    let local = system.folder(Folder::Local);
    let local = local.ok_or_else(|| Error::unexpected("there is no folder for the app"))?;
    Ok(Jobs::new(local.join(APP_NAME), Arc::clone(system)))
}

impl Real {
    pub fn new(system: Arc<dyn System>, make: Make, program: PathBuf) -> Result<Self> {
        let jobs = jobs(&system)?;
        // Looking at the launchers can already write a new list.
        let lost = jobs.accounts.is_lost();
        let real = Self {
            jobs,
            system,
            make,
            program,
            content: Mutex::default(),
            reading: Mutex::default(),
            pictures: Mutex::default(),
            list_lost: AtomicBool::default(),
            updates: None,
            update_folder: Mutex::default(),
            failed: Mutex::default(),
            tcno: Mutex::default(),
            shell: None,
            check: Mutex::default(),
            has_task: Mutex::default(),
        };
        let lost = real.note_error("look_at_list", lost).unwrap_or_default();
        real.list_lost.store(lost, Ordering::Relaxed);
        let looked = real.look_for_new_launchers();
        real.note_error("first_look", looked);
        real.read_again();
        Ok(real)
    }

    /// Lets the app check the Steam logins every day.
    pub fn with_shell(mut self, shell: Box<dyn Shell>) -> Self {
        self.shell = Some(shell);
        self
    }

    /// Lets the app offer updates from there.
    pub fn with_updates(mut self, source: Option<Source>) -> Self {
        self.updates = source;
        let settings = self.jobs.settings.read().ok();
        let update = settings.and_then(|settings| self.offered(&settings));
        self.show(|content| content.update = update);
        self
    }

    /// Nothing if this build has no source, or if the app runs with administrator rights. Everything
    /// it downloads would get these rights as well.
    fn updates(&self) -> Option<Updates<'_>> {
        let source = self
            .updates
            .clone()
            .filter(|_| !self.system.is_elevated())?;
        let folder = self.jobs.folder();
        Some(Updates::new(&*self.system, source, folder, Version::own()))
    }

    /// The version for the Update button.
    fn offered(&self, settings: &settings::Settings) -> Option<Version> {
        self.updates()?;
        update::offered(settings, Version::own())
    }

    /// Deletes the installer of the last update. Only the copy that has the place may do this, because
    /// another one could be downloading. It waits for up to 5 seconds if the installer still runs.
    pub fn empty_update_folder(&self) {
        if let Some(updates) = self.updates() {
            let _one_at_a_time = lock(&self.update_folder);
            self.note_error("empty_update_folder", updates.empty_folder());
        }
    }

    fn update(&self, version: Version, talk: &Talk) -> Result<Done, Stopped> {
        let updates = self.updates().ok_or(Problem::UpdateNotDownloaded)?;
        let _one_at_a_time = lock(&self.update_folder);
        let installed = updates.install(version, |step| talk.report(Report::Update(step)));
        if let Err(failed) = installed {
            // The log has only a code of an error. Without one, the problem says more.
            let error = match failed.error {
                Error::Unexpected(_) => failed.problem.clone().into(),
                error => error,
            };
            self.note_error::<()>("update", Err(error));
            return Err(failed.problem.into());
        }
        self.system.sleep(LAST_LINE);
        Ok(Done::HandedOver)
    }

    /// Notes that today's look for a new version has begun, or says no if it is not time for one. Two
    /// clicks on the window never lead to two looks, because this happens before the look.
    fn begin_look(&self) -> Result<bool> {
        let now = self.system.now();
        if !update::is_due(&self.jobs.settings.read()?, now) {
            return Ok(false);
        }
        self.jobs.settings.change(|settings| {
            let is_due = update::is_due(settings, now);
            if is_due {
                settings.last_update_check = Some(now);
            }
            is_due
        })
    }

    fn launchers(&self, settings: &settings::Settings) -> Launchers {
        (self.make)(&self.system, &self.jobs, settings)
    }

    /// At the first start this is every launcher. Later these are only the ones of an update.
    fn look_for_new_launchers(&self) -> Result<()> {
        let settings = self.jobs.settings.read()?;
        let mut launchers = self.launchers(&settings);
        launchers.retain(|l| !settings.known.iter().any(|key| key == l.key()));
        if launchers.is_empty() {
            return Ok(());
        }
        let keys: Vec<_> = launchers.iter().map(|l| l.key()).collect();
        let found = launchers.iter().filter(|l| l.find().is_some());
        let found: Vec<_> = found.map(|l| l.key()).collect();
        let now = self.system.now();
        self.jobs.settings.change(|settings| {
            show_new(settings, &keys, |key| found.contains(&key));
            settings.stats_since.get_or_insert(now);
        })
    }

    fn read(&self, before: &Content) -> Content {
        let settings = self.jobs.settings.read();
        let known = settings.as_ref().ok();
        let launchers = self.launchers(&known.cloned().unwrap_or_default());
        // The question about an interrupted job needs its launcher, also a hidden one.
        let noted = self.jobs.interrupted().ok().flatten();
        let noted = noted.map(|note| note.launcher);
        let found = launchers.iter().filter(|l| l.find().is_some());
        let found: HashSet<_> = found.map(|l| l.key()).collect();
        let is_shown = |key: &str| {
            noted.as_deref() == Some(key)
                || match known {
                    Some(settings) => is_shown(settings, key, |key| found.contains(key)),
                    // The file cannot be read at the moment.
                    None => before.launcher(key).is_some(),
                }
        };
        let saved = self.jobs.accounts.read();
        let saved = saved.as_ref().ok();
        let view = |l: &dyn Launcher| self.launcher(l, saved, before.launcher(l.key()));
        let mut shown: Vec<_> = launchers
            .iter()
            .filter(|l| is_shown(l.key()))
            .map(|l| view(&**l))
            .collect();
        if shown.is_empty() {
            let steam = launchers.iter().find(|l| l.key() == STEAM);
            shown.extend(steam.or(launchers.first()).map(|l| view(&**l)));
        }
        let all_launchers = launchers.iter().map(|l| LauncherEntry {
            id: l.key().into(),
            name: shown_name(l.key()).into(),
            icon: launcher_icon(l.key()),
            found: found.contains(l.key()),
            shown: shown.iter().any(|view| view.id == l.key()),
        });
        // Of two names for the same program, one is enough.
        let all_launchers = all_launchers.filter(|entry| match successor(&entry.id) {
            Some(new) => entry.found && !found.contains(new),
            None => true,
        });
        let since = known.and_then(|settings| settings.stats_since);
        Content {
            all_launchers: all_launchers.collect(),
            launchers: shown,
            settings: known.map(|settings| self.settings(settings)),
            stats_since: since.map(|since| self.system.utc_to_local(since).date()),
            update: known.and_then(|settings| self.offered(settings)),
            renews: true,
        }
    }

    /// If the launcher's files or the app's own cannot be read, the window goes on with what it
    /// knows, but shows nobody as signed in.
    fn launcher(
        &self,
        launcher: &dyn Launcher,
        saved: Option<&Accounts>,
        before: Option<&views::Launcher>,
    ) -> views::Launcher {
        let key = launcher.key();
        let known = launcher.accounts().unwrap_or_default();
        let rows = self.jobs.list(launcher);
        let rows = self.note_error("list", rows).or_else(|| {
            let saved = saved?.of(key);
            Some(accounts::list(saved, &SignedIn::Nobody))
        });
        let (accounts, signed_in) = match rows {
            Some(rows) => {
                let current = rows.iter().find(|row| row.signed_in).map(shown_id);
                let views = rows.iter().map(|row| self.account(key, row, &known));
                (views.collect(), current)
            }
            None => (before.map(|l| l.accounts.clone()).unwrap_or_default(), None),
        };
        let counted = saved.and_then(|saved| {
            let mut launchers = saved.launchers();
            launchers.find_map(|(name, counted)| (name == key).then_some(counted))
        });
        views::Launcher {
            id: key.into(),
            name: shown_name(key).into(),
            kind: kind(key),
            icon: launcher_icon(key),
            accounts,
            signed_in,
            switches: counted.map_or(0, |saved| saved.switches.into()),
            switch_seconds: counted.map_or(0.0, |saved| saved.seconds),
        }
    }

    fn account(&self, launcher: &str, row: &Row, known: &[Known]) -> views::Account {
        let account = &row.account;
        let own = account
            .picture
            .then(|| self.stored(launcher, account, true));
        // Steam keeps its pictures itself, and of the others there is a copy.
        let theirs = known.iter().find(|known| known.id == account.id);
        let theirs = match theirs.and_then(|known| known.picture.as_ref()) {
            Some(Stored::File(file)) => self.picture(file),
            _ => self.stored(launcher, account, false),
        };
        let name = [&account.name, &account.login, &account.id];
        let name = name.into_iter().find(|name| !name.is_empty());
        views::Account {
            id: shown_id(row),
            name: name.cloned().unwrap_or_default(),
            login: account.login.clone(),
            label: (!account.label.is_empty()).then(|| account.label.clone()),
            picture: theirs,
            own_picture: own.flatten(),
            last_used: account.last_used,
            ends: account.ends,
            uses: account.uses.into(),
        }
    }

    fn stored(&self, launcher: &str, account: &accounts::Account, own: bool) -> Option<Picture> {
        if account.file.is_empty() {
            return None;
        }
        self.picture(&self.jobs.picture(launcher, &account.file, own))
    }

    /// Nothing if there is no such file, or if it is not a picture.
    fn picture(&self, file: &Path) -> Option<Picture> {
        let about = fs::metadata(file).ok()?;
        let stamp = (about.modified().ok(), about.len());
        if let Some((read, picture)) = lock(&self.pictures).get(file)
            && *read == stamp
        {
            return picture.clone();
        }
        let picture = read_picture(file).and_then(|bytes| Picture::from_file(&bytes).ok());
        lock(&self.pictures).insert(file.into(), (stamp, picture.clone()));
        picture
    }

    fn settings(&self, settings: &settings::Settings) -> views::Settings {
        views::Settings {
            warn: settings.warn,
            warn_days: settings.warn_days,
            renew: match settings.renew {
                settings::Renew::Off => Renewal::Off,
                settings::Renew::Away => Renewal::Away,
            },
            on_close: match settings.on_close {
                settings::OnClose::Icon => OnClose::Icon,
                settings::OnClose::Quit => OnClose::Quit,
            },
            start_with_windows: autostart::starts_with_windows(&*self.system).unwrap_or(false),
            stats: settings.stats,
        }
    }

    /// Loads a picture and shows it. Says no if there is nothing new to show.
    fn load_picture(&self, missing: &Missing, is_open: &dyn Fn() -> bool) -> bool {
        let load = AssertUnwindSafe(|| self.jobs.load_picture(missing, is_open));
        let loaded = catch_unwind(load).unwrap_or_else(|_| Err(Error::unexpected("a crash")));
        if let Err(error) = &loaded {
            lock(&self.failed).insert(missing.clone());
            // Not the address, because it can contain the ID of the account.
            let details = [
                ("launcher", Detail::launcher(&missing.launcher)),
                ("code", error.into()),
            ];
            let now = self.system.now();
            self.jobs.log.write(now, "picture_not_loaded", &details);
        }
        if !loaded.unwrap_or(false) {
            return false;
        }
        // Otherwise a reading that has begun before the picture was there would hide it again.
        let _reading = lock(&self.reading);
        let (key, id) = (&*missing.launcher, &*missing.account);
        let picture = self.picture(&self.jobs.picture(key, &missing.file, false));
        self.show(|content| {
            let launcher = content.launchers.iter_mut().find(|l| l.id == key);
            let account = launcher.and_then(|l| l.accounts.iter_mut().find(|a| a.id == id));
            if let Some(account) = account {
                account.picture = picture;
            }
        });
        true
    }

    /// Changes only what the window shows, after the same change was saved.
    fn show(&self, change: impl FnOnce(&mut Content)) {
        change(&mut lock(&self.content));
    }

    /// The name for the files of this account. The signed-in account is not in the list before its
    /// first switch, so it is added here.
    fn file_of(&self, address: &Address) -> Result<String> {
        let (key, id) = (address.launcher.as_str(), address.account.as_str());
        let accounts = self.jobs.accounts.read()?;
        if let Some(account) = accounts.find(key, id).filter(|a| !a.file.is_empty()) {
            return Ok(account.file.clone());
        }
        let launchers = self.launchers(&self.jobs.settings.read()?);
        let launcher = launchers.iter().find(|l| l.key() == key);
        let launcher = launcher.ok_or(Problem::LauncherNotFound)?;
        match launcher.signed_in()? {
            SignedIn::Account(known) if known.id == id => {
                let file = random_name()?;
                let accounts = &self.jobs.accounts;
                let account = accounts.change(|a| a.login_saved(key, &known, &file))?;
                Ok(account.file)
            }
            _ => Err(Error::unexpected("this account is not saved yet")),
        }
    }

    /// Passes the job on to a copy with administrator rights, if the user has agreed to that.
    fn hand_over(&self, request: &Request) -> Result<bool> {
        let rights = [Problem::RunsAsAdministrator, Problem::NeedsAdministrator];
        let agreed = rights.iter().any(|p| request.answers.agreed(p));
        if !agreed || self.system.is_elevated() {
            return Ok(false);
        }
        self.jobs.hand_over(request).map(|()| true)
    }

    /// The job that puts the account of an interrupted job back.
    fn put_back(&self, instead_of: &Job) -> Job {
        let note = self.jobs.interrupted().ok().flatten();
        let previous = note.as_ref().and_then(|note| note.previous.as_ref());
        let previous = previous.map(|account| account.id.clone());
        // What the user has agreed to for another job does not count for this one.
        let answers = match instead_of.task {
            Task::PutBack(_) => instead_of.answers.clone(),
            _ => Default::default(),
        };
        Job {
            launcher: note.map_or_else(|| instead_of.launcher.clone(), |note| note.launcher),
            task: Task::PutBack(previous),
            answers,
        }
    }

    fn stopped(&self, job: &Job, stopped: switch::Stopped) -> Stopped {
        let previous = stopped.previous.as_deref();
        let again = match stopped.again {
            switch::Again::Same => None,
            switch::Again::Open => Some(Job {
                task: Task::Open(job.task.account().map(Into::into)),
                ..job.clone()
            }),
            switch::Again::PutBack => Some(self.put_back(job)),
        };
        Stopped {
            error: stopped.error,
            previous: previous.map(|account| account.shown_name().into()),
            again: again.map(Box::new),
        }
    }

    /// The log gets the kind of the error. Its text can hold a path.
    fn note_error<T>(&self, doing: &'static str, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                let details = [("doing", Detail::Text(doing)), ("code", (&error).into())];
                self.jobs.log.write(self.system.now(), "ignored", &details);
                None
            }
        }
    }
}

impl Backend for Real {
    fn clock(&self) -> &dyn Clock {
        &*self.system
    }

    fn content(&self) -> Content {
        lock(&self.content).clone()
    }

    fn relabel(
        &self,
        address: &Address,
        label: Option<String>,
        picture: Option<Picture>,
    ) -> Result<()> {
        let (key, id) = (&*address.launcher, &*address.account);
        let file = self.jobs.picture(key, &self.file_of(address)?, true);
        // The list may name a picture only if it is there.
        if let Some(png) = picture.as_ref().and_then(Picture::png) {
            fsutil::write(&file, png)?;
        }
        self.jobs.accounts.change(|accounts| {
            accounts.set_label(key, id, label.as_deref().unwrap_or_default());
            accounts.set_picture(key, id, picture.is_some());
        })?;
        if picture.is_none() {
            // A picture that stays behind does no harm.
            let _ = fsutil::remove(&file);
        }
        self.show(|content| {
            let launcher = content.launchers.iter_mut().find(|l| l.id == key);
            let account = launcher.and_then(|l| l.accounts.iter_mut().find(|a| a.id == id));
            if let Some(account) = account {
                account.label = label;
                account.own_picture = picture;
            }
        });
        Ok(())
    }

    fn save_settings(&self, new: views::Settings) -> Result<()> {
        if autostart::starts_with_windows(&*self.system)? != new.start_with_windows {
            autostart::start_with_windows(&*self.system, &self.program, new.start_with_windows)?;
        }
        self.jobs.settings.change(|settings| {
            settings.warn = new.warn;
            settings.warn_days = new.warn_days;
            settings.renew = match new.renew {
                Renewal::Off => settings::Renew::Off,
                Renewal::Away => settings::Renew::Away,
            };
            settings.on_close = match new.on_close {
                OnClose::Icon => settings::OnClose::Icon,
                OnClose::Quit => settings::OnClose::Quit,
            };
            settings.stats = new.stats;
        })?;
        self.show(|content| content.settings = Some(new));
        Ok(())
    }

    fn clear_stats(&self) -> Result<()> {
        let now = self.system.now();
        self.jobs.accounts.change(Accounts::clear_stats)?;
        let since = &self.jobs.settings;
        since.change(|settings| settings.stats_since = Some(now))?;
        let today = self.system.utc_to_local(now).date();
        self.show(|content| content.clear_stats(today));
        Ok(())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        // A file that cannot be read is told as a picture that cannot be used.
        os::choose(Wanted::Picture).map(|file| read_picture(&file).unwrap_or_default())
    }

    fn show_launcher(&self, id: &str, shown: bool) -> Result<()> {
        let all = self.content().all_launchers;
        let is_installed = |key: &str| all.iter().any(|entry| entry.id == key && entry.found);
        let is_last = self.jobs.settings.change(|settings| {
            let mut new = settings.clone();
            new.launchers.entry(id.into()).or_default().shown = shown;
            let is_last = !KEYS
                .into_iter()
                .any(|key| is_shown(&new, key, is_installed));
            if !is_last {
                *settings = new;
            }
            is_last
        })?;
        if is_last {
            return Err(Error::unexpected("the last launcher cannot be hidden"));
        }
        self.read_again();
        Ok(())
    }

    fn choose_launcher_program(&self, id: &str) -> Result<bool> {
        let Some(program) = os::choose(Wanted::Program) else {
            return Ok(false);
        };
        self.use_program(id, program)?;
        Ok(true)
    }

    fn games(&self) -> Vec<Game> {
        let launchers = self.launchers(&self.jobs.settings.read().unwrap_or_default());
        let steam = launchers.iter().find(|launcher| launcher.key() == STEAM);
        let found = steam.and_then(|steam| steam.find());
        found.map_or_else(Vec::new, |steam| library::installed(&steam.folder))
    }

    fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
        // The signed-in account is in the window before its first switch, although it is not saved.
        let content = self.content();
        let is_shown = |id: &str| {
            content
                .launcher(STORE)
                .and_then(|l| l.account(id))
                .is_some()
        };
        let known = microsoft::accounts::known(&*self.system)?;
        let known = known.into_iter().map(|known| KnownAccount {
            here: is_shown(&known.id),
            id: known.id,
            mail: known.login,
        });
        Ok(known.collect())
    }

    fn add_microsoft_account(&self, id: &str) -> Result<String> {
        let known = microsoft::accounts::known(&*self.system)?;
        let known = known.into_iter().find(|known| known.id == id);
        let known = known.ok_or(Problem::AccountUnknownToWindows)?;
        let file = random_name()?;
        self.jobs
            .accounts
            .change(|accounts| accounts.login_saved(STORE, &known, &file))?;
        self.read_again();
        Ok(known.id)
    }

    fn tcno_accounts(&self) -> Result<TcnoList> {
        let here = self.jobs.accounts.read()?;
        let list = self.with_tcno(|tcno| tcno.list(&here))?;
        let accounts = list.accounts.into_iter().map(|found| TcnoAccount {
            launcher: found.launcher.into(),
            launcher_name: shown_name(found.launcher).into(),
            used: OffsetDateTime::parse(&found.last_used, &Rfc3339)
                .map(|used| Ago::of(Some(used), &*self.system).to_string())
                .unwrap_or_default(),
            id: found.id,
            name: found.name,
            state: match found.state {
                State::Ready => TcnoState::Ready,
                State::AlreadyHere => TcnoState::AlreadyHere,
                State::NeedsSignIn => TcnoState::NeedsSignIn,
                State::NoLauncher => TcnoState::NoLauncher,
            },
        });
        Ok(TcnoList {
            accounts: accounts.collect(),
            unreadable: list
                .unreadable
                .into_iter()
                .map(|key| shown_name(key).into())
                .collect(),
        })
    }

    fn choose_tcno_folder(&self) -> Result<bool> {
        let Some(folder) = os::choose(Wanted::Folder) else {
            return Ok(false);
        };
        self.use_tcno_folder(folder)?;
        Ok(true)
    }

    fn first_job(&self) -> Result<Option<Job>, Problem> {
        let settings = self.jobs.settings.read().map(|_| ());
        let files = settings.and_then(|()| self.jobs.accounts.read().map(|_| ()));
        if let Err(Error::Problem(problem)) = files {
            return Err(problem);
        }
        // A note that cannot be read counts as well.
        if !matches!(self.jobs.interrupted(), Ok(None)) {
            let content = self.content();
            let first = content.launchers.first();
            return Ok(Some(self.put_back(&Job {
                launcher: first.map(|l| l.id.clone()).unwrap_or_default(),
                task: Task::LeaveIt,
                answers: Default::default(),
            })));
        }
        if self.list_lost.swap(false, Ordering::Relaxed) {
            return Err(Problem::AccountListLost);
        }
        files
            .map(|()| None)
            .map_err(|_| Problem::AccountListUnreadable)
    }

    fn first_note(&self) -> Option<String> {
        let own = Version::own();
        let settings = &self.jobs.settings;
        let last = self
            .note_error("last_version", settings.read())?
            .last_version;
        if last == Some(own.to_string()) {
            return None;
        }
        let note = settings.change(|settings| update::note(settings, own));
        self.note_error("last_version", note)?
    }

    fn look_for_update(&self) -> bool {
        let Some(updates) = self.updates() else {
            return false;
        };
        if self.note_error("begin_look", self.begin_look()) != Some(true) {
            return false;
        }
        let looked = updates.look();
        let now = self.system.now();
        let settings = &self.jobs.settings;
        let saved = settings.change(|settings| {
            update::remember(settings, now, &looked);
            self.offered(settings)
        });
        self.note_error("look_for_update", looked);
        let Some(update) = self.note_error("remember_update", saved) else {
            return false;
        };
        // A reading that began before would bring back the old version.
        let _one_at_a_time = lock(&self.reading);
        self.show(|content| content.update = update);
        true
    }

    fn opened_last(&self) -> (Option<String>, Option<WindowPlace>) {
        let settings = self.jobs.settings.read().unwrap_or_default();
        (settings.last_launcher, settings.window)
    }

    fn remember(&self, launcher: &str, place: Option<WindowPlace>) {
        let saved = self.jobs.settings.change(|settings| {
            settings.last_launcher = Some(launcher.into());
            settings.window = place.or(settings.window);
        });
        self.note_error("remember", saved);
    }

    fn read_again(&self) {
        let _one_at_a_time = lock(&self.reading);
        let before = self.content();
        let content = self.read(&before);
        *lock(&self.content) = content;
    }

    fn load_pictures(&self, is_open: &dyn Fn() -> bool, loaded: &dyn Fn()) {
        if self.system.is_elevated() {
            return;
        }
        let missing = self.jobs.missing_pictures();
        for missing in self
            .note_error("missing_pictures", missing)
            .unwrap_or_default()
        {
            if !is_open() || !self.system.is_online() {
                return;
            }
            let is_shown = self.content().launcher(&missing.launcher).is_some();
            let has_failed = lock(&self.failed).contains(&missing);
            if is_shown && !has_failed && self.load_picture(&missing, is_open) {
                loaded();
            }
        }
    }

    fn check_logins(&self, begins: bool, stops: &dyn Fn() -> bool) -> bool {
        let Some(shell) = &self.shell else {
            return false;
        };
        let mut check = lock(&self.check);
        // The task starts three times a day, and a check of the same day goes on.
        let is_new = |check: &Check| check.day != daily::today(&*self.system);
        if begins && check.as_ref().is_none_or(is_new) {
            *check = Some(Check::new(&*self.system));
        }
        let Some(running) = &mut *check else {
            return false;
        };
        let pc = daily::Pc {
            system: &self.system,
            jobs: &self.jobs,
            make: &|settings| self.launchers(settings),
            shell: &**shell,
            stops,
        };
        let looked = pc.look(running);
        if !looked.goes_on {
            *check = None;
            // The check can have removed the task.
            *lock(&self.has_task) = None;
        }
        if looked.has_worked {
            self.read_again();
        }
        looked.goes_on
    }

    fn sync_daily_task(&self) {
        let Some(shell) = &self.shell else {
            return;
        };
        let Some(wanted) = daily::task_is_wanted(&self.jobs) else {
            return;
        };
        let mut has_task = lock(&self.has_task);
        if *has_task == Some(wanted) {
            return;
        }
        match shell.sync_task(wanted) {
            Ok(()) => *has_task = Some(wanted),
            Err(error) => {
                let details = [
                    ("doing", Detail::Text("sync_task")),
                    ("code", daily::task_code(error)),
                ];
                self.jobs.log.write(self.system.now(), "ignored", &details);
            }
        }
    }

    fn renewal_of(&self, code: &str) -> Option<Job> {
        let accounts = self.note_error("take_code", self.jobs.renewals.take(code))??;
        if self.content().launcher(STEAM).is_none() {
            // The display shows only launchers of the list.
            let shown = self.show_launcher(STEAM, true);
            self.note_error("show_steam", shown);
        }
        Some(Job {
            launcher: STEAM.into(),
            task: Task::Renew(accounts),
            answers: Default::default(),
        })
    }

    fn show_example(&self) {
        let content = self.content();
        let warn_days = content.settings.unwrap_or_default().warn_days;
        let steam = content.launcher(STEAM);
        let notice = steam.and_then(|steam| daily::example(steam, warn_days, &*self.system));
        let (Some(shell), Some(notice)) = (&self.shell, notice) else {
            return;
        };
        let shown = shell.show(&Toast {
            title: &notice.title,
            body: &notice.body,
            picture: None,
            action: ToastAction::Open {
                label: notice.action.clone().unwrap_or_default(),
            },
            dismiss: notice.dismiss,
        });
        if let Err(error) = shown {
            let details = [
                ("doing", Detail::Text("show_example")),
                ("code", daily::toast_code(error)),
            ];
            self.jobs.log.write(self.system.now(), "ignored", &details);
        }
    }

    fn run(&self, job: &Job, talk: &Talk) -> Result<Done, Stopped> {
        if let Task::Update(version) = job.task {
            return self.update(version, talk);
        }
        if let Task::Import(chosen) = &job.task {
            return Ok(Done::Imported(self.import(chosen, talk)?));
        }
        let Some(task) = task(job) else {
            return Err(Problem::SwitchFailed.into());
        };
        let request = Request {
            task,
            answers: job.answers.clone(),
        };
        if self.hand_over(&request)? {
            return Ok(Done::HandedOver);
        }
        let mut launchers = self.launchers(&self.jobs.settings.read()?);
        let name = match &job.task {
            Task::Remove(id) => self.name_of(&job.launcher, id),
            _ => String::new(),
        };
        #[cfg(feature = "demo")]
        let talk = &Slow(talk);
        let ended = self.jobs.run(&mut launchers, &request, talk);
        let ended = ended.map_err(|stopped| self.stopped(job, stopped));
        self.read_again();
        Ok(match ended? {
            switch::Done::Nothing if matches!(job.task, Task::Remove(_)) => Done::Removed(name),
            done => translated(done),
        })
    }
}

/// For check 2 of the design: with `RASWITCHER_PAUSE` a tester has 30 seconds to end the app between
/// the new login and the launcher's start.
#[cfg(feature = "demo")]
struct Slow<'a>(&'a Talk);

#[cfg(feature = "demo")]
impl raswitcher_core::launcher::Progress for Slow<'_> {
    fn step(&self, step: raswitcher_core::launcher::Step) {
        use raswitcher_core::launcher::Step;
        if step == Step::Starting && std::env::var_os("RASWITCHER_PAUSE").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        self.0.step(step);
    }

    fn account(&self, id: &str) {
        self.0.account(id);
    }

    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }

    fn says_signed_in(&self) -> bool {
        self.0.says_signed_in()
    }
}

impl Real {
    /// The job that another copy of the app has left, as the window knows it.
    pub fn job_of(&self, request: Request) -> Job {
        let (launcher, task) = match request.task {
            jobs::Task::Switch {
                launcher,
                account,
                wish,
            } => (launcher, Task::Switch(account, wish)),
            jobs::Task::SignIn { launcher, account } => (launcher, Task::SignIn(account)),
            jobs::Task::Remove { launcher, account } => (launcher, Task::Remove(account)),
            jobs::Task::Add { launcher } => (launcher, Task::Add),
            jobs::Task::Renew { accounts, .. } => (STEAM.into(), Task::Renew(accounts)),
            jobs::Task::Open { launcher } => (launcher, Task::Open(None)),
            jobs::Task::PutBack => (String::new(), Task::PutBack(None)),
            jobs::Task::LeaveIt => (String::new(), Task::LeaveIt),
        };
        let job = Job {
            launcher,
            task,
            answers: request.answers,
        };
        match job.task {
            Task::PutBack(_) => self.put_back(&job),
            _ => job,
        }
    }

    /// Keeps the program that the user has chosen for this launcher, and shows the launcher.
    pub fn use_program(&self, launcher: &str, program: PathBuf) -> Result<()> {
        self.jobs.settings.change(|settings| {
            let launcher = settings.launchers.entry(launcher.into()).or_default();
            launcher.program = Some(program);
            launcher.shown = true;
        })?;
        self.read_again();
        Ok(())
    }

    /// Looks for the accounts of TcNo in this folder until the app ends.
    pub fn use_tcno_folder(&self, folder: PathBuf) -> Result<()> {
        import::find_in(&folder, &*self.system).ok_or(Problem::TcnoNotFound)?;
        *lock(&self.tcno) = Some(folder);
        Ok(())
    }

    fn with_tcno<T>(&self, work: impl FnOnce(&Tcno) -> Result<T>) -> Result<T> {
        let chosen = lock(&self.tcno).clone();
        let chosen = chosen.and_then(|folder| import::find_in(&folder, &*self.system));
        let data = chosen.or_else(|| import::find(None, &*self.system));
        let data = data.ok_or(Problem::TcnoNotFound)?;
        let settings = self.jobs.settings.read()?;
        let launchers = self.launchers(&settings);
        let found = launchers.iter().filter(|l| l.find().is_some());
        let found: HashSet<_> = found.map(|l| l.key()).collect();
        let steam = settings.launchers.get(STEAM);
        work(&Tcno {
            data: &data,
            system: &*self.system,
            steam: steam.and_then(|steam| steam.program.as_deref()),
            // The window does not show a launcher that has a successor on this PC.
            has_launcher: &|key| {
                found.contains(key) && !successor(key).is_some_and(|new| found.contains(new))
            },
        })
    }

    /// Copies the accounts, and shows every launcher that has got one.
    fn import(&self, chosen: &[TcnoId], talk: &Talk) -> Result<Imported> {
        let is = |id: &TcnoId, found: &Found| id.0 == found.launcher && id.1 == found.id;
        let mut next = |found: &Found| {
            if let Some(at) = chosen.iter().position(|id| is(id, found)) {
                talk.report(Report::Copying(at));
            }
        };
        let (results, guard) = self.with_tcno(|tcno| tcno.import(&self.jobs, chosen, &mut next))?;
        // One that TcNo has deleted meanwhile has no result.
        let mut failed = chosen.to_vec();
        let mut already_here = Vec::new();
        let mut launchers = Vec::new();
        for result in results {
            let found = result.account;
            if found.state == State::AlreadyHere {
                failed.retain(|id| !is(id, &found));
                already_here.push((found.launcher.into(), found.id));
                continue;
            }
            let Ok(account) = result.result else {
                continue;
            };
            failed.retain(|id| !is(id, &found));
            launchers.push(found.launcher);
            if let Some(picture) = &found.picture {
                let taken = self.take_picture(found.launcher, &account, picture);
                self.note_error("import_picture", taken);
            }
        }
        let shown = self.jobs.settings.change(|settings| {
            for key in &launchers {
                let launcher = settings.launchers.entry((*key).into());
                launcher.or_default().shown = true;
            }
        });
        self.note_error("show_imported", shown);
        drop(guard);
        self.read_again();
        Ok(Imported {
            failed,
            already_here,
            launcher: launchers.first().map(|key| (*key).into()),
        })
    }

    /// Keeps a copy of a picture from TcNo. A damaged one must not end the import by a crash.
    fn take_picture(
        &self,
        key: &str,
        account: &accounts::Account,
        from: &SavedPicture,
    ) -> Result<()> {
        let png = catch_unwind(|| picture::from_file(&from.file));
        let png = png.unwrap_or_else(|_| Err(Error::unexpected("a crash")))?;
        fsutil::write(&self.jobs.picture(key, &account.file, from.own), &png)?;
        if !from.own {
            return Ok(());
        }
        let accounts = &self.jobs.accounts;
        accounts.change(|accounts| accounts.set_picture(key, &account.id, true))
    }

    fn name_of(&self, launcher: &str, id: &str) -> String {
        let content = self.content();
        let account = content.launcher(launcher).and_then(|l| l.account(id));
        account.map(|a| a.shown_name().into()).unwrap_or_default()
    }
}

/// The job for `core`. Nothing for an update or an import.
fn task(job: &Job) -> Option<jobs::Task> {
    let launcher = job.launcher.clone();
    Some(match &job.task {
        Task::Switch(account, wish) => jobs::Task::Switch {
            launcher,
            account: account.clone(),
            wish: *wish,
        },
        Task::SignIn(account) => jobs::Task::SignIn {
            launcher,
            account: account.clone(),
        },
        Task::Remove(account) => jobs::Task::Remove {
            launcher,
            account: account.clone(),
        },
        Task::Add => jobs::Task::Add { launcher },
        Task::Open(_) => jobs::Task::Open { launcher },
        Task::PutBack(_) => jobs::Task::PutBack,
        Task::LeaveIt => jobs::Task::LeaveIt,
        Task::Renew(accounts) => jobs::Task::Renew {
            accounts: accounts.clone(),
            automatic: false,
        },
        Task::Update(_) | Task::Import(_) => return None,
    })
}

fn translated(done: switch::Done) -> Done {
    match done {
        switch::Done::Switched {
            confirmed,
            game_started,
            ..
        } => Done::Switched {
            confirmation: if confirmed {
                Confirmation::Confirmed
            } else {
                Confirmation::NotConfirmed
            },
            game_started,
        },
        switch::Done::SignedIn {
            account,
            was_saved,
            instead_of,
            not_remembered,
        } => Done::SignedIn(NewLogin {
            account: account.id,
            is_new: !was_saved,
            instead_of: instead_of.map(|account| account.id),
            not_remembered,
        }),
        switch::Done::Renewed { logins, early } => {
            let of = |wanted| {
                let logins = logins.iter().filter(move |(_, outcome)| *outcome == wanted);
                logins.map(|(account, _)| account)
            };
            let ids = |wanted| of(wanted).map(|account| account.id.clone()).collect();
            let long = of(Outcome::Renewed).chain(of(Outcome::NotNeeded));
            let ends = long.filter_map(|account| account.ends);
            Done::Renewed {
                // Without such a login, nobody reads the date.
                until: ends.min().unwrap_or(OffsetDateTime::UNIX_EPOCH),
                renewed: ids(Outcome::Renewed),
                not_needed: ids(Outcome::NotNeeded),
                failed: ids(Outcome::NotRenewed),
                refused: ids(Outcome::Refused),
                early,
            }
        }
        switch::Done::PutBack(account) => Done::PutBack(account.map(|account| account.id)),
        switch::Done::Nothing => Done::Nothing,
    }
}

fn shown_id(row: &Row) -> String {
    let id = &row.account.id;
    if id.is_empty() { WITHOUT_ID } else { id }.into()
}

fn read_picture(file: &Path) -> Option<Vec<u8>> {
    let mut bytes = vec![];
    let file = fs::File::open(file).ok()?;
    // One byte more than allowed, so that a larger file is refused and not cut.
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn kind(key: &str) -> Kind {
    match key {
        STEAM => Kind::Steam,
        "Xbox" => Kind::Xbox,
        STORE => Kind::Store,
        _ => Kind::Recipe,
    }
}
