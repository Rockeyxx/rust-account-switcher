//! The second thread. It does one job at a time and reports each step to the window.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use raswitcher_core::{
    error::{Problem, Result},
    launcher::{Answers, Confirmation, Progress, Step},
    os::Clock,
};
use time::OffsetDateTime;

use crate::{
    clock::PcClock,
    pictures::Picture,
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

    fn remove(&self, account: &Address) -> Result<()>;

    fn save_settings(&self, settings: Settings) -> Result<()>;

    /// Clears usage counts, including hidden launchers, and starts counting from today.
    fn clear_stats(&self) -> Result<()>;

    /// Shows or hides a launcher that is already found on this PC.
    /// The real version updates `settings.json`, refuses to hide the last shown launcher,
    /// and keeps the launcher's saved accounts.
    fn show_launcher(&self, id: &str, shown: bool) -> Result<()>;

    /// Lets the user choose the program file for a launcher that was not found.
    /// The real version saves the chosen path in `settings.json` and shows the launcher.
    /// Returns `Ok(false)` when the user cancels the dialog.
    fn choose_launcher_program(&self, id: &str) -> Result<bool>;

    /// Lists the Microsoft accounts that Windows already knows, marking those already saved
    /// under Microsoft Store. The real version reads `IdentityCRL\UserExtendedProperties`.
    fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>>;

    /// Adds one of the Microsoft accounts that Windows already knows to the Microsoft Store
    /// without signing in again, returning the saved account's ID.
    fn add_microsoft_account(&self, id: &str) -> Result<String>;

    /// Lets the user choose a picture file. Nothing means that they chose none.
    fn choose_picture(&self) -> Option<Vec<u8>>;

    /// Does a job. Only the second thread calls it.
    fn run(&self, job: &Job, talk: &Talk) -> Result<Done>;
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
    /// Signs in to this account with its saved login.
    Switch(String),
    /// The same, but the login has ended or cannot be used, so the user signs in to the account.
    SignIn(String),
    /// Adds the account that the user signs in to.
    Add,
    Renew(Vec<String>),
}

impl Task {
    /// The one account that the job is about.
    pub fn account(&self) -> Option<&str> {
        match self {
            Self::Switch(account) | Self::SignIn(account) => Some(account),
            Self::Add | Self::Renew(_) => None,
        }
    }
}

/// How a job ended that met no problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Switched(Confirmation),
    /// The ID of the account that the user has signed in to.
    Added(String),
    Renewed {
        /// The end of the renewed logins.
        until: OffsetDateTime,
        renewed: Vec<String>,
        failed: Vec<String>,
    },
}

#[derive(Debug)]
pub enum Report {
    Step(Step),
    /// A renewal has reached this account.
    Account(String),
    /// `Error::Cancelled` means that the user pressed Cancel, and the earlier account is back.
    Ended(Result<Done>),
}

/// The jobs of the window. Jobs that arrive during another one wait.
pub struct Worker {
    jobs: mpsc::Sender<(Job, Arc<Talk>)>,
    reports: mpsc::Sender<Report>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Worker {
    /// After every report it calls `wake`, so that the window reads `reports`.
    pub fn start(
        backend: Arc<dyn Backend>,
        reports: mpsc::Sender<Report>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (jobs, waiting) = mpsc::channel::<(Job, Arc<Talk>)>();
        thread::spawn(move || {
            for (job, talk) in waiting {
                // A crash must not leave the window in a job that never ends.
                let ended = catch_unwind(AssertUnwindSafe(|| backend.run(&job, &talk)))
                    .unwrap_or_else(|_| Err(Problem::SwitchFailed.into()));
                talk.report(Report::Ended(ended));
            }
        });
        Self {
            jobs,
            reports,
            wake: Arc::new(wake),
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
        // The thread catches every crash of a job, so it is still there.
        let _ = self.jobs.send((job, Arc::clone(&talk)));
        talk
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

    fn cancelled(&self) -> bool {
        *self.slot() == Some(Wish::Cancel)
    }

    fn says_signed_in(&self) -> bool {
        self.wait(Duration::ZERO) == Some(Wish::SignedIn)
    }
}

/// No launchers at all. Step 2 of the design puts the real ones in its place.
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

    fn remove(&self, _: &Address) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn save_settings(&self, _: Settings) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn clear_stats(&self) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn show_launcher(&self, _: &str, _: bool) -> Result<()> {
        Err(Problem::LauncherNotFound.into())
    }

    fn choose_launcher_program(&self, _: &str) -> Result<bool> {
        Ok(false)
    }

    fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
        Ok(Vec::new())
    }

    fn add_microsoft_account(&self, _: &str) -> Result<String> {
        Err(Problem::LauncherNotFound.into())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        None
    }

    fn run(&self, _: &Job, _: &Talk) -> Result<Done> {
        Err(Problem::LauncherNotFound.into())
    }
}
