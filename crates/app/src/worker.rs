//! The second thread, which does one job at a time and reports each step to the window, and the
//! third one, which loads pictures.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use raswitcher_core::{
    error::{Error, Problem, Result},
    launcher::{self, Answers, Confirmation, Progress, Step},
    os::Clock,
    settings::WindowPlace,
    steam::{library::Game, renew::Early},
};
use time::OffsetDateTime;

use crate::{
    clock::PcClock,
    pictures::Picture,
    update::{self, Version},
    views::{Content, Settings},
};

/// What the window needs from the code behind it. The demo is one, the real launchers are another.
pub trait Backend: Send + Sync {
    fn clock(&self) -> &dyn Clock;

    /// All launchers and accounts as they are now.
    fn content(&self) -> Content;

    /// Sets the user's own label and picture. Without them the launcher's own ones are shown.
    fn relabel(
        &self,
        account: &Address,
        label: Option<String>,
        picture: Option<Picture>,
    ) -> Result<()>;

    fn save_settings(&self, settings: Settings) -> Result<()>;

    /// Clears usage counts, including hidden launchers, and starts counting from today.
    fn clear_stats(&self) -> Result<()>;

    /// Shows or hides a launcher that is already found on this PC.
    /// The real version updates `settings.json`, refuses to hide the last shown launcher,
    /// and keeps the launcher's saved accounts.
    fn show_launcher(&self, _id: &str, _shown: bool) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    /// Lets the user choose the program file for a launcher that was not found.
    /// The real version saves the chosen path in `settings.json` and shows the launcher.
    /// Returns `Ok(false)` when the user cancels the dialog. The window goes on working behind the
    /// dialog, so nothing may be borrowed during this call.
    fn choose_launcher_program(&self, _id: &str) -> Result<bool> {
        Ok(false)
    }

    /// Lists the Microsoft accounts that Windows already knows, marking those already saved
    /// under Microsoft Store. The real version reads `IdentityCRL\UserExtendedProperties`.
    fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
        Ok(Vec::new())
    }

    /// Adds one of the Microsoft accounts that Windows already knows to the Microsoft Store
    /// without signing in again, returning the saved account's ID.
    fn add_microsoft_account(&self, _id: &str) -> Result<String> {
        Err(Problem::LauncherNotFound.into())
    }

    /// The accounts that TcNo has saved. `Task::Import` copies them.
    fn tcno_accounts(&self) -> Result<TcnoList> {
        Ok(TcnoList::default())
    }

    /// Lets the user choose TcNo's folder. Says no if they chose none, and fails if TcNo has no
    /// accounts in there. The window goes on working behind the dialog, so nothing may be borrowed
    /// during this call.
    fn choose_tcno_folder(&self) -> Result<bool> {
        Ok(false)
    }

    /// Lets the user choose a picture file. Nothing means that they chose none.
    fn choose_picture(&self) -> Option<Vec<u8>>;

    /// The first job after the start of the app, if an earlier one was interrupted. The problem says
    /// what is wrong with the app's own files. After that job the window asks again, so that such a
    /// problem is not lost.
    fn first_job(&self) -> Result<Option<Job>, Problem> {
        Ok(None)
    }

    /// The note at the first start after an update. It is given only once.
    fn first_note(&self) -> Option<String> {
        None
    }

    /// Looks for a newer version if it is time for that, and says whether `content` has changed.
    /// This can take 10 seconds, so it has a thread of its own.
    fn look_for_update(&self) -> bool {
        false
    }

    /// The launcher and the place of the window when it was closed last.
    fn opened_last(&self) -> (Option<String>, Option<WindowPlace>) {
        (None, None)
    }

    /// Keeps these two for the next time. Without a place, the last one stays.
    fn remember(&self, _launcher: &str, _place: Option<WindowPlace>) {}

    /// The games that Steam has installed. A drive can be slow, so this has a thread of its own.
    fn games(&self) -> Vec<Game> {
        Vec::new()
    }

    /// Reads the launchers and accounts again. Until then, `content` gives the ones from before.
    /// Only the second thread calls it.
    fn read_again(&self) {}

    /// Loads the account pictures that are missing, one after the other, while `is_open` says that
    /// the window is open. It calls `loaded` after each one that is in `content` now. Only the third
    /// thread calls it.
    fn load_pictures(&self, _is_open: &dyn Fn() -> bool, _loaded: &dyn Fn()) {}

    /// Does what the daily check of the Steam logins wants now, and says whether it wants another
    /// look in a minute. `begins` means that Windows has started the check of this day. Only the
    /// second thread calls it. A renewal ends after the current account as soon as `stops` says yes.
    fn check_logins(&self, _begins: bool, _stops: &dyn Fn() -> bool) -> bool {
        false
    }

    /// Makes or removes the daily task, whichever fits the settings and the accounts. Only the second
    /// thread calls it.
    fn sync_daily_task(&self) {}

    /// The launcher and the logins of the notification with this code. A code works only once.
    fn renewal_of(&self, _code: &str) -> Option<Job> {
        None
    }

    /// Shows what a warning looks like.
    fn show_example(&self) {}

    /// Does a job. Only the second thread calls it.
    fn run(&self, job: &Job, talk: &Talk) -> Result<Done, Stopped>;
}

/// A Microsoft account that Windows already knows, for the Microsoft Store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownAccount {
    /// The Microsoft account ID (`puid` in the real app).
    pub id: String,
    pub mail: String,
    /// Already saved under the Microsoft Store launcher.
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TcnoList {
    pub accounts: Vec<TcnoAccount>,
    /// The shown names of the launchers whose list in TcNo cannot be read.
    pub unreadable: Vec<String>,
}

/// An account in TcNo, by the key of its launcher and its ID there.
pub type TcnoId = (String, String);

/// One account found in TcNo's saved data. Matches `raswitcher_core::import::accounts::Found`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TcnoAccount {
    /// Launcher key (`Platforms.json` name or `"Steam"`).
    pub launcher: String,
    /// Shown name of the launcher.
    pub launcher_name: String,
    /// TcNo's account ID inside that launcher.
    pub id: String,
    /// Name from TcNo's `ids.json`, which becomes the label after import.
    pub name: String,
    /// When TcNo has switched to it last, such as "3 months ago". Empty if TcNo does not know it.
    pub used: String,
    pub state: TcnoState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcnoState {
    Ready,
    AlreadyHere,
    NeedsSignIn,
    /// The launcher is not on this PC.
    NoLauncher,
}

impl TcnoAccount {
    pub fn is(&self, (launcher, id): &TcnoId) -> bool {
        self.launcher == *launcher && self.id == *id
    }
}

/// An account and the launcher it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub launcher: String,
    pub account: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub launcher: String,
    pub task: Task,
    /// The problems that the user has seen and wants to go on with.
    pub answers: Answers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    /// Signs in to this account with its saved login, and starts it as the menu of Steam offers.
    Switch(String, Option<launcher::Wish>),
    /// The same, but the login has ended or cannot be used, so the user signs in to the account.
    SignIn(String),
    /// Adds the account that the user signs in to.
    Add,
    Renew(Vec<String>),
    /// Only starts the launcher. This account is already set.
    Open(Option<String>),
    /// Deletes the saved login.
    Remove(String),
    /// Puts this account back after a job that was interrupted. Nothing means that nobody was
    /// signed in.
    PutBack(Option<String>),
    /// Leaves everything as the interrupted job has left it.
    LeaveIt,
    /// Installs this version of the app, or a newer one. It has nothing to do with the launcher.
    Update(Version),
    /// Copies these accounts from TcNo. They can belong to any launcher.
    Import(Vec<TcnoId>),
}

impl Task {
    /// The one account that the job is about.
    pub fn account(&self) -> Option<&str> {
        match self {
            Self::Switch(account, _) | Self::SignIn(account) | Self::Remove(account) => {
                Some(account)
            }
            Self::Open(account) | Self::PutBack(account) => account.as_deref(),
            Self::Add | Self::Renew(_) | Self::LeaveIt | Self::Update(_) | Self::Import(_) => None,
        }
    }
}

/// How a job ended that met no problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Switched {
        confirmation: Confirmation,
        /// The game was started that the user has chosen for this switch.
        game_started: bool,
    },
    SignedIn(NewLogin),
    Renewed {
        /// The end of the renewed logins and of those that did not need it.
        until: OffsetDateTime,
        renewed: Vec<String>,
        /// These had 60 days or more already.
        not_needed: Vec<String>,
        /// Steam did not renew these.
        failed: Vec<String>,
        /// These have ended, because Steam refused them.
        refused: Vec<String>,
        /// Why it stopped before the last login.
        early: Option<Early>,
    },
    /// The name of the account.
    Removed(String),
    /// The ID of the account from before the interrupted job, or nobody.
    PutBack(Option<String>),
    Imported(Imported),
    /// The launcher is open, or everything was left as it is.
    Nothing,
    /// A copy with administrator rights does the job, or the installer of an update has started. So
    /// this copy has to end.
    HandedOver,
    /// Only the demo gets here. The real app has ended by then and tells this at its next start.
    #[cfg(feature = "demo")]
    Updated(Version),
}

/// The user has signed in to an account, and its login is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewLogin {
    pub account: String,
    /// It was not in the list before.
    pub is_new: bool,
    /// The account that the user was asked for, if this is another one.
    pub instead_of: Option<String>,
    /// Steam only: without "Remember me" the login lasts only 30 days.
    pub not_remembered: bool,
}

/// How an import from TcNo ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The accounts that were chosen but not copied.
    pub failed: Vec<TcnoId>,
    /// Another copy of the app has added these since the page was opened.
    pub already_here: Vec<TcnoId>,
    /// The launcher in the window with the first new account.
    pub launcher: Option<String>,
}

/// Why a job has stopped.
#[derive(Debug)]
pub struct Stopped {
    /// `Error::Cancelled` means that the user pressed Cancel, and the earlier account is back.
    pub error: Error,
    /// The name of the account from before the job, if it is known.
    pub previous: Option<String>,
    /// What the right button starts. Nothing means the same job.
    pub again: Option<Box<Job>>,
}

impl From<Error> for Stopped {
    fn from(error: Error) -> Self {
        Self {
            error,
            previous: None,
            again: None,
        }
    }
}

impl From<Problem> for Stopped {
    fn from(problem: Problem) -> Self {
        Error::from(problem).into()
    }
}

#[derive(Debug)]
pub enum Report {
    Step(Step),
    Update(update::Step),
    /// A renewal has reached this account.
    Account(String),
    /// An import has reached the account at this place, counted from 0.
    Copying(usize),
    Ended(Result<Done, Stopped>),
    /// The accounts were read again.
    Read,
    /// The picture of an account was loaded.
    Picture,
    /// The installed games of Steam.
    Games(Vec<Game>),
    /// The daily check has had a look, and it wants another one in a minute or not.
    Checked(bool),
    /// The daily task fits the settings and the accounts.
    TaskFits,
}

/// The jobs of the window. Jobs that arrive during another one wait.
pub struct Worker {
    backend: Arc<dyn Backend>,
    orders: mpsc::Sender<Order>,
    reports: mpsc::Sender<Report>,
    wake: Arc<dyn Fn() + Send + Sync>,
    wanted: Arc<Wanted>,
}

/// What the second thread has to do.
enum Order {
    Job(Box<Job>, Arc<Talk>),
    ReadAgain(mpsc::Sender<Report>, Arc<dyn Fn() + Send + Sync>),
    /// The daily check. Yes means that it begins.
    Check(bool, mpsc::Sender<Report>, Arc<dyn Fn() + Send + Sync>),
    SyncDailyTask(mpsc::Sender<Report>, Arc<dyn Fn() + Send + Sync>),
}

/// What ends an automatic renewal.
#[derive(Default)]
struct Wanted {
    /// The jobs that wait for the second thread.
    jobs: AtomicUsize,
    /// The app has to end.
    quit: AtomicBool,
}

impl Wanted {
    fn anything(&self) -> bool {
        self.jobs.load(Ordering::SeqCst) > 0 || self.quit.load(Ordering::SeqCst)
    }
}

impl Worker {
    /// After every report it calls `wake`, so that the window reads `reports`.
    pub fn start(
        backend: Arc<dyn Backend>,
        reports: mpsc::Sender<Report>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (orders, waiting) = mpsc::channel();
        let does = Arc::clone(&backend);
        let wanted = Arc::new(Wanted::default());
        let wants = Arc::clone(&wanted);
        thread::spawn(move || {
            let sync = || {
                let _ = catch_unwind(AssertUnwindSafe(|| does.sync_daily_task()));
            };
            for order in waiting {
                match order {
                    Order::Job(job, talk) => {
                        wants.jobs.fetch_sub(1, Ordering::SeqCst);
                        // A crash must not leave the window in a job that never ends.
                        let ended = catch_unwind(AssertUnwindSafe(|| does.run(&job, &talk)))
                            .unwrap_or_else(|_| Err(Problem::SwitchFailed.into()));
                        // The app can end right after the report.
                        sync();
                        talk.report(Report::Ended(ended));
                    }
                    Order::ReadAgain(reports, wake) => {
                        let read = catch_unwind(AssertUnwindSafe(|| does.read_again()));
                        if read.is_ok() && reports.send(Report::Read).is_ok() {
                            wake();
                        }
                        // A new sign-in in Steam brings an account into the list without a job, and
                        // the first one needs the daily task.
                        sync();
                    }
                    Order::Check(begins, reports, wake) => {
                        let stops = || wants.anything();
                        let look = AssertUnwindSafe(|| does.check_logins(begins, &stops));
                        let goes_on = catch_unwind(look).unwrap_or(false);
                        let _ = reports.send(Report::Checked(goes_on));
                        wake();
                    }
                    Order::SyncDailyTask(reports, wake) => {
                        sync();
                        let _ = reports.send(Report::TaskFits);
                        wake();
                    }
                }
            }
        });
        Self {
            backend,
            orders,
            reports,
            wake: Arc::new(wake),
            wanted,
        }
    }

    /// Hands a job to the second thread. The answer is the line to that job.
    pub fn send(&self, job: Job) -> Arc<Talk> {
        let talk = Arc::new(Talk {
            reports: self.reports.clone(),
            wake: Arc::clone(&self.wake),
            wish: Mutex::new(None),
            wished: Condvar::new(),
        });
        self.wanted.jobs.fetch_add(1, Ordering::SeqCst);
        // The thread catches every crash of a job, so it is still there.
        let _ = self.orders.send(Order::Job(job.into(), Arc::clone(&talk)));
        talk
    }

    /// Has a look at the logins for the daily check.
    pub fn check_logins(&self, begins: bool) {
        let order = Order::Check(begins, self.reports.clone(), Arc::clone(&self.wake));
        let _ = self.orders.send(order);
    }

    pub fn sync_daily_task(&self) {
        let order = Order::SyncDailyTask(self.reports.clone(), Arc::clone(&self.wake));
        let _ = self.orders.send(order);
    }

    /// With yes, an automatic renewal stops after the current account.
    pub fn quit(&self, quit: bool) {
        self.wanted.quit.store(quit, Ordering::SeqCst);
    }

    pub fn read_again(&self) {
        let order = Order::ReadAgain(self.reports.clone(), Arc::clone(&self.wake));
        let _ = self.orders.send(order);
    }

    /// A slow network must not hold up a switch, so the second thread has nothing to do with this.
    pub fn look_for_update(&self) {
        let backend = Arc::clone(&self.backend);
        let (reports, wake) = (self.reports.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            if backend.look_for_update() && reports.send(Report::Read).is_ok() {
                wake();
            }
        });
    }
}

impl Worker {
    /// Reports the installed games.
    pub fn read_games(&self) {
        let backend = Arc::clone(&self.backend);
        let (reports, wake) = (self.reports.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            let games = catch_unwind(AssertUnwindSafe(|| backend.games())).unwrap_or_default();
            if reports.send(Report::Games(games)).is_ok() {
                wake();
            }
        });
    }
}

/// The third thread. A job never waits for a picture.
pub struct PictureLoader {
    asks: mpsc::Sender<()>,
    is_open: Arc<AtomicBool>,
}

impl PictureLoader {
    /// After every report it calls `wake`, like the [`Worker`].
    pub fn start(
        backend: Arc<dyn Backend>,
        reports: mpsc::Sender<Report>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (asks, waiting) = mpsc::channel();
        let is_open = Arc::new(AtomicBool::new(false));
        let window = Arc::clone(&is_open);
        thread::spawn(move || {
            let is_open = || window.load(Ordering::Relaxed);
            let loaded = || {
                if reports.send(Report::Picture).is_ok() {
                    wake();
                }
            };
            while waiting.recv().is_ok() {
                // One look is enough for all that have asked until now.
                while waiting.try_recv().is_ok() {}
                // A crash must not end the thread.
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    backend.load_pictures(&is_open, &loaded);
                }));
            }
        });
        Self { asks, is_open }
    }

    /// The app goes online only while its window is open.
    pub fn window_is_open(&self, is_open: bool) {
        self.is_open.store(is_open, Ordering::Relaxed);
        self.look();
    }

    /// Looks for missing pictures.
    pub fn look(&self) {
        if self.is_open.load(Ordering::Relaxed) {
            let _ = self.asks.send(());
        }
    }
}

/// What the user has pressed during a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Cancel,
    /// "I'm signed in"
    SignedIn,
}

/// The line between a running job and the window.
pub struct Talk {
    reports: mpsc::Sender<Report>,
    wake: Arc<dyn Fn() + Send + Sync>,
    wish: Mutex<Option<Wish>>,
    wished: Condvar,
}

impl Talk {
    /// Called by the window.
    pub fn wish(&self, wish: Wish) {
        let mut slot = self.slot();
        if *slot != Some(Wish::Cancel) {
            *slot = Some(wish);
        }
        self.wished.notify_all();
    }

    /// Called by the job. Waits until the user presses something, but no longer than `limit`.
    /// Cancel stays, and "I'm signed in" is told once.
    pub fn wait(&self, limit: Duration) -> Option<Wish> {
        let until = Instant::now() + limit;
        let mut slot = self.slot();
        while slot.is_none() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let woken = self.wished.wait_timeout(slot, left);
            slot = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        slot.take_if(|wish| *wish == Wish::SignedIn).or(*slot)
    }

    pub fn report(&self, report: Report) {
        // Nobody listens any more if the window is closed.
        let _ = self.reports.send(report);
        (self.wake)();
    }

    fn slot(&self) -> MutexGuard<'_, Option<Wish>> {
        self.wish.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Progress for Talk {
    fn step(&self, step: Step) {
        self.report(Report::Step(step));
    }

    fn account(&self, id: &str) {
        self.report(Report::Account(id.into()));
    }

    fn cancelled(&self) -> bool {
        *self.slot() == Some(Wish::Cancel)
    }

    fn says_signed_in(&self) -> bool {
        self.wait(Duration::ZERO) == Some(Wish::SignedIn)
    }
}

/// No launchers at all. This is what a system without a layer in `core` shows.
pub struct Nothing(pub PcClock);

impl Backend for Nothing {
    fn clock(&self) -> &dyn Clock {
        &self.0
    }

    fn content(&self) -> Content {
        Content::default()
    }

    fn relabel(&self, _: &Address, _: Option<String>, _: Option<Picture>) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn save_settings(&self, _: Settings) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn clear_stats(&self) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        None
    }

    fn run(&self, _: &Job, _: &Talk) -> Result<Done, Stopped> {
        Err(Problem::LauncherNotFound.into())
    }
}
