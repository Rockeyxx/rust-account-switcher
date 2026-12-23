//! The jobs of the app, one at a time on the whole PC, and `pending.json`, the job for a copy that
//! runs as administrator.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::accounts::{self, Accounts, Row};
use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;
use crate::journal::{Journal, Note};
use crate::launcher::{Answers, Forgotten, Launcher, Progress, SignedIn, Wish};
use crate::log::{Detail, Log};
use crate::os::{JobGuard, System};
use crate::picture::Pictures;
use crate::settings::{DataFile, Settings};
use crate::steam;
use crate::steam::renew::{self, Order, RenewFile};
use crate::switch::{self, Again, Done, Goal, Stopped, Work};
use crate::vault::{Vault, is_file_name};

pub mod web_pictures;

/// What the user or the app wants. A launcher is named by its key, an account by its ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Switch {
        launcher: String,
        account: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wish: Option<Wish>,
    },
    Add {
        launcher: String,
    },
    /// A new sign-in to a saved account.
    SignIn {
        launcher: String,
        account: String,
    },
    /// Renews saved Steam logins. The daily check does this without the user, and then `automatic`
    /// is true.
    Renew {
        accounts: Vec<String>,
        automatic: bool,
    },
    /// Only starts the launcher.
    Open {
        launcher: String,
    },
    /// Deletes a saved login. The signed-in account cannot be removed.
    Remove {
        launcher: String,
        account: String,
    },
    /// Puts the account back after a job that was interrupted.
    PutBack,
    /// Leaves everything as the interrupted job left it.
    LeaveIt,
}

/// A task with the answers that the user has given so far. Every task begins without answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub task: Task,
    pub answers: Answers,
}

impl Request {
    pub fn new(task: Task) -> Self {
        Self {
            task,
            answers: Answers::default(),
        }
    }
}

/// The app's own folder with everything that jobs need.
pub struct Jobs {
    system: Arc<dyn System>,
    folder: PathBuf,
    pub settings: DataFile<Settings>,
    pub accounts: DataFile<Accounts>,
    pub vault: Vault,
    pub pictures: Pictures,
    pub log: Log,
    pub renewals: RenewFile,
    journal: Journal,
}

impl Jobs {
    /// `folder` is the folder of the app, such as `%LocalAppData%\RASwitcher`.
    pub fn new(folder: impl Into<PathBuf>, system: Arc<dyn System>) -> Self {
        let folder = folder.into();
        Self {
            settings: DataFile::new(&folder, "settings"),
            accounts: DataFile::new(&folder, "accounts"),
            vault: Vault::new(folder.join("Vault"), system.clone()),
            pictures: Pictures::new(&folder),
            log: Log::new(folder.join("Logs")),
            renewals: RenewFile::new(&folder),
            journal: Journal::new(&folder),
            system,
            folder,
        }
    }

    /// The note of a job that was interrupted. Every start of the app looks for it before anything
    /// else, and runs [`Task::PutBack`] if there is one.
    pub fn interrupted(&self) -> Result<Option<Note>> {
        self.journal.read()
    }

    /// The account list of a launcher, with the signed-in account first.
    pub fn list(&self, launcher: &dyn Launcher) -> Result<Vec<Row>> {
        let signed_in = launcher.signed_in()?;
        let mut saved = self.accounts.read()?.of(launcher.key()).to_vec();
        let before = saved.clone();
        launcher.refresh(&mut saved)?;
        if saved != before {
            saved = self.accounts.change(|accounts| {
                let accounts = accounts.of_mut(launcher.key());
                // Read again, because another thread can have changed a label meanwhile.
                launcher.refresh(accounts).map(|()| accounts.clone())
            })??;
            for account in before {
                if !saved.iter().any(|a| a.id == account.id) {
                    self.delete_pictures(launcher.key(), &account.file);
                }
            }
        }
        Ok(accounts::list(&saved, &signed_in))
    }

    /// Does one job from start to end. If an earlier job was interrupted, its account is put back
    /// first, and the new job stops with `Interrupted` if this needs a question.
    /// `PutBack` alone stops with `AlreadySignedIn` if there is nothing to put back.
    pub fn run(
        &self,
        launchers: &mut [Box<dyn Launcher>],
        request: &Request,
        progress: &dyn Progress,
    ) -> Result<Done, Stopped> {
        let _guard = self.begin().map_err(Stopped::new)?;
        let mut jobs = Launchers {
            jobs: self,
            launchers,
            answers: &request.answers,
            progress,
        };
        if let Some(done) = jobs.after_interruption(&request.task)? {
            return Ok(done);
        }
        match &request.task {
            Task::Switch {
                launcher,
                account,
                wish,
            } => switch::run(jobs.work(launcher)?, Goal::Switch(account, *wish)),
            Task::Add { launcher } => switch::run(jobs.work(launcher)?, Goal::Add),
            Task::SignIn { launcher, account } => {
                switch::run(jobs.work(launcher)?, Goal::SignIn(account))
            }
            Task::Renew {
                accounts,
                automatic,
            } => {
                let order = Order {
                    accounts,
                    automatic: *automatic,
                    file: &self.renewals,
                };
                renew::run(jobs.work(steam::KEY)?, &order)
            }
            Task::Open { launcher } => switch::open(jobs.work(launcher)?),
            Task::Remove { launcher, account } => {
                let work = jobs.work(launcher)?;
                self.remove(work.launcher, account).map_err(Stopped::new)
            }
            Task::PutBack | Task::LeaveIt => Ok(Done::Nothing),
        }
    }

    /// Takes the lock for one job, and deletes what an interrupted one has left in the work folder.
    pub(crate) fn begin(&self) -> Result<Box<dyn JobGuard>> {
        let guard = match self.system.begin_job() {
            Ok(guard) => guard.ok_or(Problem::BusyForOtherUser)?,
            Err(error) if error.cause() == Some(Cause::AccessDenied) => {
                return Err(Problem::BusyForOtherUser.into());
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = self.vault.empty_work() {
            let details = [
                ("doing", Detail::Text("empty_work")),
                ("code", (&error).into()),
            ];
            self.log.write(self.system.now(), "ignored", &details);
        }
        Ok(guard)
    }

    fn remove(&self, launcher: &mut dyn Launcher, id: &str) -> Result<Done> {
        let key = launcher.key().to_owned();
        let Some(account) = self.accounts.read()?.find(&key, id).cloned() else {
            return Ok(Done::Nothing);
        };
        if let SignedIn::Account(known) = launcher.signed_in()?
            && known.id == id
        {
            return Err(Error::unexpected("the signed-in account cannot be removed"));
        }
        let now = self.system.now();
        match launcher.forget(&account)? {
            Forgotten::Gone => {
                self.accounts.change(|accounts| accounts.remove(&key, id))?;
                self.delete_pictures(&key, &account.file);
            }
            Forgotten::WhenClosed => self.accounts.change(|accounts| {
                let of_launcher = accounts.of_mut(&key);
                if let Some(account) = of_launcher.iter_mut().find(|a| a.id == id) {
                    account.removed_at = Some(now);
                }
            })?,
        }
        Ok(Done::Nothing)
    }

    fn delete_pictures(&self, launcher: &str, file: &str) {
        if is_file_name(file) {
            for own in [false, true] {
                // A picture that stays behind does no harm.
                let _ = fsutil::remove(&self.picture(launcher, file, own));
            }
        }
    }

    /// Where the picture of an account is: the user's own, or a copy of the launcher's.
    pub fn picture(&self, launcher: &str, file: &str, own: bool) -> PathBuf {
        self.pictures.place(launcher, file, own)
    }

    // The job for a copy that runs as administrator

    /// Starts the app again as administrator and leaves the job for it. After this the app has to
    /// end. Fails with `AdministratorRefused` or `NotAnAdministrator`, and then nothing has changed.
    pub fn hand_over(&self, request: &Request) -> Result<()> {
        if !self.system.can_elevate() {
            return Err(Problem::NotAnAdministrator.into());
        }
        let user = self.system.user_id()?;
        let pending = Pending {
            version: Pending::VERSION,
            user: user.clone(),
            created: self.system.now(),
            request: request.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&pending)
            .map_err(|_| Error::unexpected("the job cannot be written as JSON"))?;
        fsutil::write(&self.pending_path(), &bytes)?;
        let args = ["--resume".into(), std::process::id().to_string(), user];
        let restarted = self.system.restart_as_administrator(&args);
        if restarted.is_err() {
            let _ = fs::remove_file(self.pending_path());
        }
        restarted
    }

    /// Takes the job that another copy has left for this one. It is deleted before it is used, so it
    /// can never run twice. Nothing if it is older than 2 minutes or from another Windows user.
    pub fn take_pending(&self) -> Result<Option<Request>> {
        let path = self.pending_path();
        let bytes = match fsutil::read(&path) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(None),
            bytes => bytes?,
        };
        fsutil::remove(&path)?;
        let Ok(pending) = serde_json::from_slice::<Pending>(&bytes) else {
            return Ok(None);
        };
        let age = self.system.now() - pending.created;
        let fits = pending.version == Pending::VERSION
            && pending.user == self.system.user_id()?
            && (Duration::ZERO..=Pending::MAX_AGE).contains(&age);
        Ok(fits.then_some(pending.request))
    }

    fn pending_path(&self) -> PathBuf {
        self.folder.join("pending.json")
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

#[derive(Serialize, Deserialize)]
struct Pending {
    version: u32,
    /// The ID of the Windows user.
    user: String,
    #[serde(with = "time::serde::rfc3339")]
    created: OffsetDateTime,
    request: Request,
}

impl Pending {
    const VERSION: u32 = 1;
    const MAX_AGE: Duration = Duration::minutes(2);
}

struct Launchers<'a> {
    jobs: &'a Jobs,
    launchers: &'a mut [Box<dyn Launcher>],
    answers: &'a Answers,
    progress: &'a dyn Progress,
}

impl Launchers<'_> {
    fn work(&mut self, key: &str) -> Result<Work<'_>, Stopped> {
        let launcher = self.launchers.iter_mut().find(|l| l.key() == key);
        let launcher = launcher.ok_or_else(|| Stopped::new(Problem::LauncherNotFound))?;
        Ok(Work {
            system: &*self.jobs.system,
            launcher: &mut **launcher,
            accounts: &self.jobs.accounts,
            settings: &self.jobs.settings,
            journal: &self.jobs.journal,
            log: &self.jobs.log,
            answers: self.answers,
            progress: self.progress,
        })
    }

    /// Settles the note of an interrupted job. Returns something if that was the whole task.
    fn after_interruption(&mut self, task: &Task) -> Result<Option<Done>, Stopped> {
        let leave_it = *task == Task::LeaveIt;
        let note = match self.jobs.journal.read() {
            Ok(Some(note)) => note,
            Ok(None) => return Ok(None),
            Err(Error::Unexpected(_)) => return self.damaged_note(leave_it),
            Err(error) => return Err(Stopped::new(error)),
        };
        if leave_it {
            // The launcher can be gone by now. Its note has to go all the same.
            if let Ok(work) = self.work(&note.launcher) {
                work.launcher.finish(true).map_err(Stopped::new)?;
            }
            self.jobs.journal.delete().map_err(Stopped::new)?;
            return Ok(Some(Done::Nothing));
        }
        let previous = note.previous.clone().map(Box::new);
        let work = self.work(&note.launcher).map_err(|_| Stopped {
            error: Problem::Interrupted.into(),
            previous,
            again: Again::PutBack,
        })?;
        match switch::put_back(work, note) {
            Err(Stopped {
                error: Error::Problem(Problem::AlreadySignedIn),
                ..
            }) if *task != Task::PutBack => Ok(None),
            done => Ok((*task == Task::PutBack).then_some(done?)),
        }
    }

    /// Nobody knows any more which account has to come back, so the user has to sign in by hand.
    fn damaged_note(&mut self, leave_it: bool) -> Result<Option<Done>, Stopped> {
        let asked = self.answers.ask(Problem::Interrupted);
        if !leave_it && let Err(question) = asked {
            return Err(Stopped {
                again: Again::PutBack,
                ..Stopped::new(question)
            });
        }
        for launcher in &mut *self.launchers {
            launcher.finish(true).map_err(Stopped::new)?;
        }
        self.jobs.journal.delete().map_err(Stopped::new)?;
        if leave_it {
            Ok(Some(Done::Nothing))
        } else {
            Err(Stopped::new(Problem::PreviousNotPutBack))
        }
    }
}
