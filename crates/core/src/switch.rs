//! The six steps of a switch, adding an account, and the way back after a failure.
//!
//! | The job has reached | What a failure or a crash leads to |
//! | --- | --- |
//! | `Start` | Nothing has changed |
//! | `Closed` | Nothing has changed either, so the launcher only starts again if it was open |
//! | `Writing`, `Waiting` | The previous account is put back |
//! | `Written`, `Saved` | The target stays, or the account that has just signed in |

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use time::OffsetDateTime;

use crate::accounts::{Account, Accounts};
use crate::error::{Cause, Error, Problem, Result};
use crate::journal::{Before, Journal, Kind, Note};
use crate::launcher::{
    Answers, Confirmation, How, Known, Launcher, Offline, Progress, Saving, SignedIn, Step, Wish,
};
use crate::log::{Detail, Log};
use crate::os::System;
use crate::settings::{DataFile, Settings};
use crate::steam::renew::{Early, Outcome};
use crate::vault::random_name;

/// Calls a function of the launcher with the job as its last argument.
macro_rules! launcher_call {
    ($run:expr, $function:ident($($argument:expr),*)) => {
        $run.work.launcher.$function($($argument,)* &$crate::launcher::Job {
            started: $run.started,
            how: $run.how(),
            answers: $run.work.answers,
            progress: &$run.display,
        })
    };
}
pub(crate) use launcher_call;

/// How often the way back is tried when a launcher starts again by itself, or a file cannot be
/// written.
const TRIES: u32 = 3;

/// How long the way back waits for an update of the launcher. Cancel does not count there, and an
/// update that broke off would hold it up forever.
const UPDATES_WITHIN: Duration = Duration::from_secs(10 * 60);

/// What a job works with.
pub struct Work<'a> {
    pub system: &'a dyn System,
    pub launcher: &'a mut dyn Launcher,
    pub accounts: &'a DataFile<Accounts>,
    pub settings: &'a DataFile<Settings>,
    pub journal: &'a Journal,
    pub log: &'a Log,
    pub answers: &'a Answers,
    pub progress: &'a dyn Progress,
}

/// What the user wants. The text is the ID of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal<'a> {
    Switch(&'a str, Option<Wish>),
    /// A new account.
    Add,
    /// A new sign-in to a saved account.
    SignIn(&'a str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Switched {
        account: Account,
        /// Whether the launcher has shown the account. If not, the display says so.
        confirmed: bool,
        /// Whether the game was started that the user has chosen for this switch.
        game_started: bool,
    },
    SignedIn {
        account: Account,
        /// Whether the account was in the list before.
        was_saved: bool,
        /// The account that the user was asked for, if they have signed in with another one. It
        /// still needs a sign-in.
        instead_of: Option<Box<Account>>,
        /// Steam only: the login lasts only 30 days.
        not_remembered: bool,
    },
    /// The account from before the interrupted job, or nobody.
    PutBack(Option<Account>),
    /// Steam only: what came out for each login, and why some had no turn. The earlier account is
    /// signed in again.
    Renewed {
        logins: Vec<(Account, Outcome)>,
        early: Option<Early>,
    },
    /// The launcher was started, an account was removed, or there was nothing to do.
    Nothing,
}

/// Why a job has stopped, and what the PC looks like now.
#[derive(Debug)]
pub struct Stopped {
    /// A problem for the display, or `Cancelled`.
    pub error: Error,
    /// The account from before the job, for the texts. Nothing if nobody was signed in, or if the
    /// job stopped before it knew.
    pub previous: Option<Box<Account>>,
    pub again: Again,
}

/// What the right button of the question starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again {
    /// The same job, with the answer.
    Same,
    /// Only the start of the launcher. The account is already set.
    Open,
    /// The previous account has not been put back yet. This has to come first.
    PutBack,
}

impl Stopped {
    pub fn new(error: impl Into<Error>) -> Self {
        Self {
            error: error.into(),
            previous: None,
            again: Again::Same,
        }
    }
}

/// How far the job has come. This decides what a failure leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reached {
    Start,
    /// The launcher is closed or about to close.
    Closed,
    /// The note is on the disk, and the login is changing.
    Writing,
    /// The target's login is complete.
    Written,
    /// The launcher is open for a sign-in.
    Waiting,
    /// The new sign-in is saved.
    Saved,
}

/// Does a switch or a sign-in. The caller has made sure that there is no note of another job.
pub fn run(work: Work<'_>, goal: Goal<'_>) -> Result<Done, Stopped> {
    let mut run = Run::new(work);
    let done = caught(|| run.forward(goal));
    let result = match done {
        Ok(done) => match run.finish(true) {
            Ok(()) => Ok(done),
            Err(error) => Err(run.stopped(error, Again::Open)),
        },
        Err(error) => Err(run.back(error)),
    };
    run.log_end(&result);
    result
}

/// Puts the account back that this note names. If somebody may have used the launcher since then, it
/// asks first. If they have signed in to this account themselves, it changes nothing and stops with
/// `AlreadySignedIn`, because the login there is newer than the saved one.
pub fn put_back(work: Work<'_>, note: Note) -> Result<Done, Stopped> {
    let mut run = Run::new(work);
    run.renews = note.kind == Kind::Renew;
    run.previous.clone_from(&note.previous);
    run.offline = note.offline;
    let launcher = &*run.work.launcher;
    let used = note.opened
        || launcher.find().is_none()
        || caught(|| launcher.used_since(&note)).unwrap_or(true);
    run.note = Some(note);
    let result = run.repair(used);
    run.log_end(&result);
    result
}

/// Starts the launcher with the account that is set.
pub fn open(work: Work<'_>) -> Result<Done, Stopped> {
    let mut run = Run::new(work);
    run.reached = Reached::Written;
    run.step(Step::Starting);
    let started = caught(|| launcher_call!(run, start(false)));
    let result = match run.finish(true).and(started) {
        Ok(()) => Ok(Done::Nothing),
        Err(error) => {
            let error = run.explained(error);
            Err(run.stopped(error, Again::Open))
        }
    };
    run.log_end(&result);
    result
}

/// A crash in `step` becomes an error, so that the way back still happens.
pub(crate) fn caught<T>(step: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(step)).unwrap_or_else(|_| Err(Error::unexpected("a crash")))
}

pub(crate) struct Run<'a> {
    pub(crate) work: Work<'a>,
    pub(crate) display: Display<'a>,
    pub(crate) started: OffsetDateTime,
    pub(crate) reached: Reached,
    pub(crate) was_open: bool,
    /// A renewal goes back while the user can already have started a game. It leaves the launcher
    /// without its window, and closed if nobody was signed in.
    pub(crate) renews: bool,
    /// How the user wants to start the target.
    wish: Option<Wish>,
    /// Who was signed in before the job.
    previous: Option<Account>,
    /// Whether that account was in offline mode.
    offline: Option<Offline>,
    /// Somebody was signed in, but the app cannot save this login. The user knows that.
    previous_is_lost: bool,
    note: Option<Note>,
}

/// Writes each step into the log and passes it on to the window.
pub(crate) struct Display<'a> {
    shown: &'a dyn Progress,
    log: &'a Log,
    system: &'a dyn System,
    /// On the way back only this step is shown, and Cancel does not count any more.
    going_back: Cell<bool>,
    /// When the way back began to wait for an update.
    updates_since: Cell<Option<OffsetDateTime>>,
}

impl Progress for Display<'_> {
    fn step(&self, step: Step) {
        if self.going_back.get() && step != Step::GoingBack {
            let updates = step == Step::WaitingForUpdate;
            self.updates_since.set(updates.then(|| self.system.now()));
            return;
        }
        let step_name = ("step", Detail::Text(step.code()));
        self.log.write(self.system.now(), "step", &[step_name]);
        self.shown.step(step);
    }

    fn account(&self, id: &str) {
        self.shown.account(id);
    }

    fn cancelled(&self) -> bool {
        if self.going_back.get() {
            let since = self.updates_since.get();
            return since.is_some_and(|since| self.system.now() - since >= UPDATES_WITHIN);
        }
        self.shown.cancelled()
    }

    fn says_signed_in(&self) -> bool {
        self.shown.says_signed_in()
    }
}

impl<'a> Run<'a> {
    pub(crate) fn new(work: Work<'a>) -> Self {
        let started = work.system.now();
        let launcher = ("launcher", Detail::launcher(work.launcher.key()));
        work.log.write(started, "job", &[launcher]);
        Self {
            display: Display {
                shown: work.progress,
                log: work.log,
                system: work.system,
                going_back: Cell::new(false),
                updates_since: Cell::new(None),
            },
            work,
            started,
            reached: Reached::Start,
            was_open: false,
            renews: false,
            wish: None,
            previous: None,
            offline: None,
            previous_is_lost: false,
            note: None,
        }
    }

    // The way forward

    fn forward(&mut self, goal: Goal<'_>) -> Result<Done> {
        self.step(Step::Checking);
        if self.work.launcher.find().is_none() {
            return Err(Problem::LauncherNotFound.into());
        }
        let (target, not_listed) = match goal {
            Goal::Switch(id, _) | Goal::SignIn(id) => {
                let (account, known) = self.account(id)?;
                (Some(account), known)
            }
            Goal::Add => (None, None),
        };
        // The user can also agree to a new sign-in after `check` has found that the login is lost.
        let lost = [Problem::LoginUnusable, Problem::AccountUnknownToWindows];
        let signs_in = match goal {
            Goal::Switch(..) => lost.iter().any(|p| self.work.answers.agreed(p)),
            Goal::Add | Goal::SignIn(_) => true,
        };
        if let Goal::Switch(_, wish) = goal {
            // Nobody knows yet to which account the user signs in then. The question says that the
            // wish does not count.
            self.wish = wish.filter(|_| !signs_in);
        }
        if self.work.launcher.signed_in()? == SignedIn::Unreadable {
            self.work.answers.ask(Problem::SignedInUnreadable)?;
        }
        let written = if signs_in { None } else { target.as_ref() };
        launcher_call!(self, check(written))?;
        self.was_open = self.work.launcher.is_open()?;

        let kind = match (signs_in, &target) {
            (false, _) => Kind::Switch,
            (true, Some(_)) => Kind::SignIn,
            (true, None) => Kind::Add,
        };
        if signs_in && !self.work.launcher.can_sign_out() {
            return self.sign_in_by_hand(kind, target);
        }

        self.reached = Reached::Closed;
        self.step(Step::Closing);
        launcher_call!(self, close())?;
        self.save_previous()?;
        if let (Some(target), Some(known)) = (written, &not_listed) {
            self.add_to_list(known, &target.file)?;
        }
        self.write(kind, written)?;
        match target {
            Some(target) if !signs_in => self.open_and_confirm(target),
            asked_for => {
                self.reached = Reached::Waiting;
                self.mark_opened()?;
                self.step(Step::Starting);
                launcher_call!(self, start(false))?;
                self.wait_for_sign_in(Step::WaitingForSignIn, asked_for)
            }
        }
    }

    /// The account from the list. Steam also knows accounts that are not in it yet, and then this
    /// says what Steam knows.
    fn account(&self, id: &str) -> Result<(Account, Option<Known>)> {
        if let Some(account) = self.work.accounts.read()?.find(self.key(), id) {
            return Ok((account.clone(), None));
        }
        let known = self.work.launcher.accounts()?;
        let known = known.into_iter().find(|known| known.id == id);
        let known = known.ok_or(Problem::LoginUnusable)?;
        let account = Account {
            file: random_name()?,
            ..Account::from_known(&known)
        };
        Ok((account, Some(known)))
    }

    pub(crate) fn save_previous(&mut self) -> Result<()> {
        self.step(Step::Saving);
        // Asked again, because the launcher can have changed something when it closed.
        let known = match self.work.launcher.signed_in()? {
            SignedIn::Nobody => return Ok(()),
            SignedIn::Unreadable => {
                self.work.answers.ask(Problem::SignedInUnreadable)?;
                self.previous_is_lost = true;
                return Ok(());
            }
            SignedIn::Account(known) => Some(known),
            SignedIn::New => None,
        };
        if let Some(known) = &known {
            let accounts = self.work.accounts.read()?;
            let saved = accounts.find(self.key(), &known.id);
            if let Some(saved) = saved
                && self.work.launcher.has_signed_out(saved)?
            {
                return Ok(());
            }
        }
        let (saved, _) = self.save(known.as_ref(), None, Saving::BeforeSwitch)?;
        self.offline = known.and_then(|known| known.offline);
        let (key, now) = (self.key(), self.work.system.now());
        self.work
            .accounts
            .change(|accounts| accounts.was_signed_in(key, &saved.id, now))?;
        self.previous = Some(saved);
        Ok(())
    }

    /// Saves the login that is there now, for the account that it belongs to. `asked_for` counts
    /// only if the launcher does not say who it is.
    fn save(
        &mut self,
        known: Option<&Known>,
        asked_for: Option<&Account>,
        saving: Saving,
    ) -> Result<(Account, Known)> {
        let accounts = self.work.accounts.read()?;
        let mut into = match known {
            Some(known) => accounts
                .find(self.key(), &known.id)
                .cloned()
                .unwrap_or_else(|| Account::from_known(known)),
            None => asked_for.cloned().unwrap_or_default(),
        };
        if into.file.is_empty() {
            into.file = random_name()?;
        }
        let saved = launcher_call!(self, save_current(&into, saving))?;
        let same = into.id.is_empty() || into.id == saved.id;
        if saved.id.is_empty() || !same {
            return Err(Error::unexpected("the login belongs to another account"));
        }
        let account = self.add_to_list(&saved, &into.file)?;
        if account.file != into.file {
            return Err(Error::unexpected("the login was saved under another name"));
        }
        Ok((account, saved))
    }

    fn add_to_list(&self, known: &Known, file: &str) -> Result<Account> {
        let key = self.key();
        self.work
            .accounts
            .change(|accounts| accounts.login_saved(key, known, file))
    }

    /// Step 4, with the note before it.
    pub(crate) fn write(&mut self, kind: Kind, target: Option<&Account>) -> Result<()> {
        self.step(Step::Writing);
        self.stays_closed()?;
        let before = self.work.launcher.before()?;
        self.write_note(kind, target, before, false)?;
        self.reached = Reached::Writing;
        launcher_call!(self, write(target))?;
        self.stays_closed()
    }

    fn write_note(
        &mut self,
        kind: Kind,
        target: Option<&Account>,
        before: Before,
        opened: bool,
    ) -> Result<()> {
        let note = Note {
            kind,
            launcher: self.key().into(),
            previous: self.previous.clone(),
            offline: self.offline,
            target: target.cloned(),
            before,
            started: self.work.system.now(),
            opened,
        };
        self.work.journal.write(&note)?;
        self.note = Some(note);
        Ok(())
    }

    pub(crate) fn mark_opened(&mut self) -> Result<()> {
        if let Some(note) = &mut self.note {
            note.opened = true;
            self.work.journal.write(note)?;
        }
        Ok(())
    }

    fn stays_closed(&self) -> Result<()> {
        if self.work.launcher.is_open()? {
            return Err(Error::unexpected("the launcher was started in between"));
        }
        Ok(())
    }

    fn open_and_confirm(&mut self, target: Account) -> Result<Done> {
        self.reached = Reached::Written;
        self.step(Step::Starting);
        // The account is set, so from here on nothing of the app's own makes the switch fail. A note
        // that does not say `opened` would bring the previous account back without a question.
        let marked = self.mark_opened();
        if self.log_error("note", marked).is_none() {
            self.delete_note();
        }
        launcher_call!(self, start(false))?;
        let before = self.note.as_ref().map(|note| note.before.clone());
        self.delete_note();

        self.step(Step::Confirming);
        let confirmed = caught(|| launcher_call!(self, confirm(&target)));
        let confirmed = self
            .log_error("confirm", confirmed)
            .unwrap_or(Confirmation::NotConfirmed);
        if confirmed == Confirmation::Refused {
            self.reached = Reached::Waiting;
            let before = before.unwrap_or_default();
            self.write_note(Kind::SignIn, None, before, true)?;
            return self.wait_for_sign_in(Step::WaitingForSignIn, Some(target));
        }
        let confirmed = confirmed == Confirmation::Confirmed;
        // Before the logon Steam would drop the game, or start it with another account.
        let game_started = confirmed && self.start_game();
        self.count(&target.id, confirmed);
        Ok(Done::Switched {
            account: target,
            confirmed,
            game_started,
        })
    }

    fn start_game(&mut self) -> bool {
        let Some(Wish::Game(game)) = self.wish else {
            return false;
        };
        let details = [("number", Detail::Number(game.into()))];
        let now = self.work.system.now();
        self.work.log.write(now, "game", &details);
        let started = caught(|| self.work.launcher.start_game(game));
        self.log_error("start_game", started).is_some()
    }

    /// Notes the use of the account, and the time of a confirmed switch if the user wants stats.
    fn count(&self, id: &str, confirmed: bool) {
        let now = self.work.system.now();
        let stats = self.work.settings.read().is_ok_and(|s| s.stats);
        let took = Duration::try_from(now - self.started).unwrap_or_default();
        let counted = (confirmed && stats).then_some(took);
        let key = self.key();
        let written = self
            .work
            .accounts
            .change(|accounts| accounts.switched(key, id, now, counted));
        self.log_error("count", written);
    }

    /// For the Store. The user signs out there, so nothing is written, and the
    /// launcher does not have to close.
    fn sign_in_by_hand(&mut self, kind: Kind, asked_for: Option<Account>) -> Result<Done> {
        self.save_previous()?;
        let before = self.work.launcher.before()?;
        self.write_note(kind, None, before, true)?;
        self.reached = Reached::Waiting;
        self.step(Step::Starting);
        launcher_call!(self, start(false))?;
        self.wait_for_sign_in(Step::WaitingForSignOut, asked_for)
    }

    fn wait_for_sign_in(&mut self, step: Step, asked_for: Option<Account>) -> Result<Done> {
        const PAUSE: Duration = Duration::from_secs(1);
        self.step(step);
        let mut failed_before = false;
        loop {
            if self.display.cancelled() {
                return Err(Error::Cancelled);
            }
            if self.display.says_signed_in() {
                if let Some(done) = self.look_for_login(asked_for.as_ref())? {
                    return Ok(done);
                }
                self.step(Step::NoLoginYet);
            }
            match caught(|| launcher_call!(self, new_sign_in())) {
                Ok(Some(known)) => return self.signed_in(Some(&known), asked_for.as_ref()),
                Ok(None) => {}
                // It is asked again in a second, and the user can always cancel.
                Err(error) if !failed_before => {
                    failed_before = true;
                    self.log_error::<()>("sign_in", Err(error));
                }
                Err(_) => {}
            }
            self.work.system.sleep(PAUSE);
        }
    }

    /// After "I'm signed in". Nothing means that there is no login yet.
    fn look_for_login(&mut self, asked_for: Option<&Account>) -> Result<Option<Done>> {
        let closes = self.work.launcher.closes_before_save();
        if closes {
            launcher_call!(self, close())?;
        }
        let known = match self.work.launcher.signed_in()? {
            SignedIn::Account(known) => Some(Some(known)),
            SignedIn::New => Some(None),
            SignedIn::Nobody | SignedIn::Unreadable => None,
        };
        let done = match known {
            Some(known) => Some(self.signed_in(known.as_ref(), asked_for)?),
            None => None,
        };
        if closes {
            launcher_call!(self, start(false))?;
        }
        Ok(done)
    }

    fn signed_in(&mut self, known: Option<&Known>, asked_for: Option<&Account>) -> Result<Done> {
        let before = self.work.accounts.read()?;
        let (account, saved) = self.save(known, asked_for, Saving::AfterSignIn)?;
        self.reached = Reached::Saved;
        self.delete_note();
        self.count(&account.id, false);
        Ok(Done::SignedIn {
            was_saved: before.find(self.key(), &account.id).is_some(),
            instead_of: asked_for
                .filter(|asked| asked.id != account.id)
                .map(|asked| Box::new(asked.clone())),
            not_remembered: saved.not_remembered,
            account,
        })
    }

    // The way back

    /// Leaves the PC in one of the two good states: the previous account, or the target if its login
    /// was complete.
    pub(crate) fn back(&mut self, error: Error) -> Stopped {
        self.log_failure(&error);
        let (error, again) = match self.reached {
            Reached::Start => (self.explained(error), Again::Same),
            Reached::Closed => {
                self.delete_note();
                self.start_again();
                (self.explained(error), Again::Same)
            }
            Reached::Writing | Reached::Waiting => {
                let error = self.explained(error);
                match self.put_previous_back(self.was_open) {
                    Ok(()) if self.previous_is_lost => {
                        (Problem::PreviousNotPutBack.into(), Again::Same)
                    }
                    Ok(()) => (error, Again::Same),
                    Err(stopped) => return stopped,
                }
            }
            Reached::Written | Reached::Saved => {
                self.delete_note();
                (self.explained(error), Again::Open)
            }
        };
        // A service that does not start again is worse than the reason for the failure.
        match self.finish(true) {
            Ok(()) => self.stopped(error, again),
            Err(service) => self.stopped(service, Again::Open),
        }
    }

    fn repair(&mut self, used: bool) -> Result<Done, Stopped> {
        let launcher = &self.work.launcher;
        let can_be_believed = launcher.find().is_some() && !launcher.can_name_half_a_login();
        let already_there = if used {
            can_be_believed && self.previous_is_signed_in()
        } else {
            self.stays_as_it_is()
        };
        if already_there {
            // If the note stays, because a service does not start or it cannot be deleted, the older
            // login may come back only after a question, also when the launcher is closed again.
            let marked = self.mark_opened();
            self.log_error("note", marked);
            self.finish(true)
                .map_err(|error| self.stopped(error, Again::PutBack))?;
            self.delete_note();
            if !used {
                return Ok(Done::PutBack(self.previous.clone()));
            }
            return Err(self.stopped(Problem::AlreadySignedIn, Again::Same));
        }
        if used {
            let agreed = self.work.answers.ask(Problem::Interrupted);
            agreed.map_err(|question| self.stopped(question, Again::PutBack))?;
            if self.work.launcher.find().is_none() {
                return Err(self.stopped(Problem::LauncherNotFound, Again::PutBack));
            }
        }
        self.reached = Reached::Writing;
        self.put_previous_back(used)?;
        self.finish(true)
            .map_err(|error| self.stopped(error, Again::Open))?;
        Ok(Done::PutBack(self.previous.clone()))
    }

    /// If this fails, the note stays, and the next job or the next start of the app asks whether to
    /// try it again. Until then nothing is saved, because half a login could replace a good copy.
    pub(crate) fn put_previous_back(&mut self, start: bool) -> Result<(), Stopped> {
        self.display.going_back.set(true);
        self.step(Step::GoingBack);
        let stays = self.stays_as_it_is();
        let written = if stays { Ok(()) } else { self.write_previous() };
        let Err(error) = written else {
            // `write` repairs what the job has done to other accounts. Without it, `finish` has to do
            // that, and it needs the note.
            if stays && let Err(problem) = self.finish(true) {
                let marked = self.mark_opened();
                self.log_error("note", marked);
                return Err(self.stopped(problem, Again::PutBack));
            }
            self.delete_note();
            if start && !(self.renews && self.previous.is_none()) {
                let quietly = self.renews;
                let started = caught(|| launcher_call!(self, start(quietly)));
                self.log_error("start_again", started);
            }
            return Ok(());
        };
        self.log_failure(&error);
        let marked = self.mark_opened();
        self.log_error("note", marked);
        // A service that is still stopped is worse than the account.
        if let Err(service) = self.finish(false) {
            return Err(self.stopped(service, Again::PutBack));
        }
        let error = match self.explained(error) {
            Error::Problem(question) if can_be_answered(&question) => question,
            _ => {
                // The user can sign in there by hand.
                if start {
                    self.start_if_closed();
                }
                Problem::PreviousNotPutBack
            }
        };
        Err(self.stopped(error, Again::PutBack))
    }

    fn write_previous(&mut self) -> Result<()> {
        let previous = self.previous.clone();
        let mut result = Ok(());
        for _ in 0..TRIES {
            result = caught(|| {
                if self.renews {
                    launcher_call!(self, check(None))?;
                }
                launcher_call!(self, close())?;
                self.stays_closed()?;
                launcher_call!(self, write(previous.as_ref()))?;
                self.stays_closed()
            });
            match &result {
                Ok(()) | Err(Error::Problem(_) | Error::Cancelled) => break,
                Err(_) => {}
            }
        }
        result
    }

    /// The Store cannot go back to nobody, so a new sign-in stays there. The Xbox app and the Store
    /// are also left alone if nothing has changed.
    fn stays_as_it_is(&self) -> bool {
        let launcher = &self.work.launcher;
        if self.previous.is_some() {
            return launcher.stays_if_signed_in() && self.previous_is_signed_in();
        }
        let nobody = || matches!(caught(|| launcher.signed_in()), Ok(SignedIn::Nobody));
        !launcher.can_sign_out() || (launcher.stays_if_signed_in() && nobody())
    }

    /// Whether the launcher itself names the previous account. It does that only for a whole login.
    fn previous_is_signed_in(&self) -> bool {
        let now = caught(|| self.work.launcher.signed_in());
        match (now, &self.previous) {
            (Ok(SignedIn::Account(known)), Some(previous)) => known.id == previous.id,
            _ => false,
        }
    }

    /// Nothing has changed, so the launcher only has to be open again if it was open.
    fn start_again(&mut self) {
        if self.was_open {
            self.start_if_closed();
        }
    }

    fn start_if_closed(&mut self) {
        let started = caught(|| {
            if !self.work.launcher.is_open()? {
                let quietly = self.renews;
                launcher_call!(self, start(quietly))?;
            }
            Ok(())
        });
        self.log_error("start_again", started);
    }

    // What both ways share

    pub(crate) fn how(&self) -> How {
        if self.display.going_back.get() {
            How::AsBefore(self.offline)
        } else {
            self.wish.map_or(How::Usual, How::Wish)
        }
    }

    pub(crate) fn key(&self) -> &str {
        self.work.launcher.key()
    }

    pub(crate) fn step(&self, step: Step) {
        self.display.step(step);
    }

    /// If the note cannot be deleted, the next start of the app asks about a job that has ended.
    /// This is a nuisance and changes nothing by itself, because the note says `opened`.
    fn delete_note(&mut self) {
        let deleted = self.work.journal.delete();
        self.log_error("note", deleted);
        self.note = None;
    }

    /// Returns only an error that the display can explain.
    pub(crate) fn finish(&mut self, settled: bool) -> Result<()> {
        let finished = caught(|| self.work.launcher.finish(settled));
        match finished {
            Err(Error::Problem(problem)) => {
                self.log_failure(&Error::Problem(problem.clone()));
                Err(problem.into())
            }
            other => {
                self.log_error("finish", other);
                Ok(())
            }
        }
    }

    /// The problem that the display shows for an error.
    fn explained(&self, error: Error) -> Error {
        let changed = self.reached != Reached::Start;
        let can_elevate = self.work.system.can_elevate();
        let rights_help = can_elevate && !self.work.system.is_elevated();
        match error {
            // It already has these rights, so asking for them would never end.
            Error::Problem(Problem::NeedsAdministrator) if can_elevate && !rights_help => {
                self.explained(Error::unexpected("administrator rights do not help"))
            }
            Error::Problem(Problem::RunsAsAdministrator | Problem::NeedsAdministrator)
                if !can_elevate =>
            {
                Problem::NotAnAdministrator.into()
            }
            Error::Problem(_) | Error::Cancelled => error,
            Error::System { .. }
                if changed
                    && rights_help
                    && matches!(
                        error.cause(),
                        Some(Cause::AccessDenied | Cause::ElevationRequired)
                    ) =>
            {
                Problem::NeedsAdministrator.into()
            }
            Error::System { .. } | Error::Unexpected(_) => match self.reached {
                Reached::Written | Reached::Saved => Problem::DidNotStart.into(),
                _ => Problem::SwitchFailed.into(),
            },
        }
    }

    pub(crate) fn stopped(&self, error: impl Into<Error>, again: Again) -> Stopped {
        Stopped {
            error: error.into(),
            previous: self.previous.clone().map(Box::new),
            again,
        }
    }

    // The log

    fn log_failure(&self, error: &Error) {
        let mut details = vec![("code", error.into())];
        if let Error::Problem(Problem::DidNotClose(names) | Problem::XboxDidNotClose(names)) = error
        {
            details.push(("running", Detail::Programs(names)));
        }
        let now = self.work.system.now();
        self.work.log.write(now, "failed", &details);
    }

    /// For an error that does not change what the job does.
    pub(crate) fn log_error<T>(&self, doing: &'static str, result: Result<T>) -> Option<T> {
        result
            .map_err(|error| {
                let details = [("doing", Detail::Text(doing)), ("code", (&error).into())];
                self.work
                    .log
                    .write(self.work.system.now(), "ignored", &details);
            })
            .ok()
    }

    pub(crate) fn log_end(&self, result: &Result<Done, Stopped>) {
        let now = self.work.system.now();
        let seconds = (now - self.started).whole_seconds();
        let result = match result {
            Ok(_) => Detail::Text("ok"),
            Err(stopped) => (&stopped.error).into(),
        };
        let details = [("result", result), ("seconds", Detail::Number(seconds))];
        self.work.log.write(now, "end", &details);
    }
}

/// Whether the user can do something about it, so that the way back works at the next try.
fn can_be_answered(problem: &Problem) -> bool {
    matches!(
        problem,
        Problem::GameRuns
            | Problem::ProgramOpen(_)
            | Problem::FullScreen
            | Problem::GameNoticesKeys
            | Problem::XboxGameRuns
            | Problem::RunsAsAdministrator
            | Problem::NeedsAdministrator
            | Problem::NotAnAdministrator
    )
}
