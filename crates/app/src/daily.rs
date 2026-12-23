//! The daily check of the Steam logins. `steam/daily.rs` of `core` has the rules. This file looks at
//! the PC once a minute and does what they say. It never opens the window and never asks.

use std::{path::PathBuf, sync::Arc};

use raswitcher_core::{
    accounts::Account,
    dates::days_left,
    error::{Error, Problem, Result},
    games::user_is_here,
    jobs::{Jobs, Request, Task},
    launcher::{Picture, Progress, Step},
    log::Detail,
    os::{Clock, System},
    recipe::{install::Search, user_is_away},
    settings::{Renew, Settings},
    steam::daily::{Action, Moment, gives_up, next},
};
use time::{Date, OffsetDateTime};

use crate::{
    os::{
        self,
        task::{TaskError, should_have_daily_task},
        toast::{Toast, ToastAction, ToastError},
    },
    real::{Launchers, STEAM},
    texts::{self, DueLogin, LoginDue, NoticeText},
    views::{self, RENEWABLE},
};

/// Right after the sign-in to Windows, it can be too early for a notification. A check tries it this
/// often, once a minute.
const SHOWS_WITHIN: u32 = 10;
/// The same for a file that cannot be read or written.
const FAILS_WITHIN: u32 = 10;

/// The two things that only Windows can do.
pub trait Shell: Send + Sync {
    fn show(&self, toast: &Toast<'_>) -> Result<(), ToastError>;

    /// Makes the daily task, or removes it.
    fn sync_task(&self, wanted: bool) -> Result<(), TaskError>;
}

pub struct RealShell;

impl Shell for RealShell {
    fn show(&self, toast: &Toast<'_>) -> Result<(), ToastError> {
        os::show_toast(toast)
    }

    fn sync_task(&self, wanted: bool) -> Result<(), TaskError> {
        os::sync_daily_task(wanted)
    }
}

/// The check of one day. It can wait for many hours until the user is away.
pub struct Check {
    began: OffsetDateTime,
    pub day: Date,
    /// How often Windows did not show a notification.
    not_shown: u32,
    /// The check goes on without its notifications, and it does not count as done.
    skips_notices: bool,
    /// How many looks in a row have failed.
    failures: u32,
}

impl Check {
    pub fn new(system: &dyn System) -> Self {
        Self {
            began: system.now(),
            day: today(system),
            not_shown: 0,
            skips_notices: false,
            failures: 0,
        }
    }
}

pub fn today(system: &dyn System) -> Date {
    system.utc_to_local(system.now()).date()
}

/// What came out of one look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looked {
    /// The check wants another look in a minute.
    pub goes_on: bool,
    /// A job has run, so the accounts can have changed.
    pub has_worked: bool,
}

/// Whether a start by the daily task has nothing to do. A damaged account list is left for the
/// window, because the next reading would hide the damage.
pub fn is_needless(system: &dyn System, jobs: &Jobs) -> bool {
    let is_done = || {
        let state = jobs.renewals.read()?;
        Ok::<_, Error>(jobs.interrupted()?.is_none() && state.last_check == Some(today(system)))
    };
    jobs.accounts.is_lost().unwrap_or(true) || is_done().unwrap_or(false)
}

/// Whether the daily task has something to do. Nothing if that is not known at the moment.
pub fn task_is_wanted(jobs: &Jobs) -> Option<bool> {
    let settings = jobs.settings.read().ok()?;
    let accounts = jobs.accounts.read().ok()?;
    let has_account = accounts.of(STEAM).iter().any(|a| a.removed_at.is_none());
    let away = settings.renew == Renew::Away;
    Some(should_have_daily_task(has_account, settings.warn, away))
}

/// The PC as the check sees it.
pub struct Pc<'a> {
    pub system: &'a Arc<dyn System>,
    pub jobs: &'a Jobs,
    pub make: &'a dyn Fn(&Settings) -> Launchers,
    pub shell: &'a dyn Shell,
    /// The user wants something else, or the app has to end.
    pub stops: &'a dyn Fn() -> bool,
}

/// What happened after one answer of the rules.
enum Then {
    AskAgain,
    Wait,
    End,
}

impl Pc<'_> {
    /// Does everything that can be done now.
    pub fn look(&self, check: &mut Check) -> Looked {
        let mut looked = Looked {
            goes_on: true,
            has_worked: false,
        };
        // Everything has its turn only once, so a mistake cannot repeat a notification or a job
        // without end. The next look comes in a minute.
        let mut done = Vec::new();
        while !(self.stops)() {
            let then = self.ask_rules(check).and_then(|(action, steam)| {
                let kind = std::mem::discriminant(&action);
                if done.contains(&kind) {
                    return Ok(Then::Wait);
                }
                done.push(kind);
                looked.has_worked |= matches!(action, Action::PutBack | Action::Renew(_));
                self.act(check, action, &steam)
            });
            match then {
                Ok(Then::AskAgain) => check.failures = 0,
                Ok(Then::Wait) => {
                    check.failures = 0;
                    break;
                }
                Ok(Then::End) => {
                    looked.goes_on = false;
                    break;
                }
                Err(error) => {
                    self.note("daily_check", (&error).into());
                    check.failures += 1;
                    looked.goes_on = check.failures < FAILS_WITHIN;
                    break;
                }
            }
        }
        looked
    }

    fn ask_rules(&self, check: &Check) -> Result<(Action, SteamNow)> {
        let settings = self.jobs.settings.read()?;
        let launchers = (self.make)(&settings);
        let Some(steam) = SteamNow::read(&**self.system, self.jobs, &launchers)? else {
            return Ok((Action::End, SteamNow::default()));
        };
        let mut state = self.jobs.renewals.read()?;
        if check.skips_notices {
            state.last_notified = Some(check.day);
            state.tries.values_mut().for_each(|last| last.told = true);
        }
        let away = settings.renew == Renew::Away && self.is_away(&settings);
        let action = next(&Moment {
            now: self.system.now(),
            began: check.began,
            day: check.day,
            settings: &settings,
            accounts: &steam.accounts,
            state: &state,
            // A note that cannot be read counts as well.
            interrupted: !matches!(self.jobs.interrupted(), Ok(None)),
            away,
            online: away && self.system.is_online(),
        });
        Ok((action, steam))
    }

    /// If the PC does not say it, somebody can be there.
    fn is_away(&self, settings: &Settings) -> bool {
        let chosen = settings.launchers.iter();
        let chosen = chosen.filter_map(|(key, l)| Some((key.clone(), l.program.clone()?)));
        let search = Search::new(chosen.collect());
        user_is_away(&**self.system, &search).unwrap_or(false)
    }

    fn act(&self, check: &mut Check, action: Action, steam: &SteamNow) -> Result<Then> {
        let renewals = &self.jobs.renewals;
        Ok(match action {
            Action::RemoveTask => {
                if let Err(error) = self.shell.sync_task(false) {
                    self.note("remove_task", task_code(error));
                }
                Then::End
            }
            Action::PutBack => match self.run(Task::PutBack, self.stops) {
                Ok(()) => Then::AskAgain,
                // The window has to ask the user.
                Err(_) => Then::End,
            },
            Action::Notify(due) => {
                let now = self.system.now();
                let Some(notice) = steam.warning(&**self.system, now, &due) else {
                    return Ok(Then::End);
                };
                let picture = steam.picture_of(self.jobs, &due);
                let code = renewals.new_code(due)?;
                let action = match notice.action.clone() {
                    Some(label) => ToastAction::Renew { label, code },
                    None => ToastAction::None,
                };
                if !self.show(check, &notice, action, picture) {
                    return Ok(Then::Wait);
                }
                self.was_shown(check, renewals.notified(check.day));
                Then::AskAgain
            }
            Action::AskForSignIn(refused) => {
                let notice = texts::steam_refused_notice(&steam.names(&refused));
                let picture = steam.picture_of(self.jobs, &refused);
                if !self.show(check, &notice, ToastAction::None, picture) {
                    return Ok(Then::Wait);
                }
                self.was_shown(check, renewals.told(&refused));
                Then::AskAgain
            }
            Action::Renew(accounts) => self.renew(check, accounts)?,
            Action::Wait => Then::Wait,
            Action::End => {
                if !check.skips_notices {
                    renewals.checked(check.day)?;
                }
                Then::End
            }
        })
    }

    /// Says whether Windows has taken the notification.
    fn show(
        &self,
        check: &mut Check,
        notice: &NoticeText,
        action: ToastAction,
        picture: Option<PathBuf>,
    ) -> bool {
        let shown = self.shell.show(&Toast {
            title: &notice.title,
            body: &notice.body,
            picture: picture.as_deref(),
            action,
            dismiss: notice.dismiss,
        });
        if let Err(error) = shown {
            self.note("show_notification", toast_code(error));
            check.not_shown += 1;
            check.skips_notices = check.not_shown >= SHOWS_WITHIN;
        }
        shown.is_ok()
    }

    /// If this cannot be written, the same notification must not come back every minute.
    fn was_shown(&self, check: &mut Check, written: Result<()>) {
        if let Err(error) = written {
            self.note("notified", (&error).into());
            check.skips_notices = true;
        }
    }

    fn renew(&self, check: &Check, accounts: Vec<String>) -> Result<Then> {
        let before = self.jobs.renewals.read()?;
        let stops = || {
            (self.stops)()
                || user_is_here(&**self.system)
                || gives_up(check.began, self.system.now())
        };
        let task = Task::Renew {
            accounts,
            automatic: true,
        };
        Ok(match self.run(task, &stops) {
            // The user has come back, which the next answer of the rules takes into account.
            Ok(()) | Err(Error::Cancelled) => Then::AskAgain,
            // Another Windows user has a job running, and that says nothing about Steam.
            Err(Error::Problem(Problem::BusyForOtherUser)) => Then::Wait,
            // Without a trace in `renew.json`, the next look would begin the same renewal again.
            Err(_) if self.jobs.renewals.read()? == before => Then::End,
            Err(_) => Then::AskAgain,
        })
    }

    fn run(&self, task: Task, stops: &dyn Fn() -> bool) -> Result<()> {
        let mut launchers = (self.make)(&self.jobs.settings.read()?);
        let request = Request::new(task);
        let ended = self.jobs.run(&mut launchers, &request, &Quiet(stops));
        ended.map(drop).map_err(|stopped| {
            self.note("daily_job", (&stopped.error).into());
            stopped.error
        })
    }

    /// The log gets the kind of the error. Its text can hold a path.
    fn note(&self, doing: &'static str, code: Detail) {
        let details = [("doing", Detail::Text(doing)), ("code", code)];
        self.jobs.log.write(self.system.now(), "ignored", &details);
    }
}

pub fn toast_code(error: ToastError) -> Detail<'static> {
    match error {
        ToastError::InvalidCode => Detail::Text("InvalidCode"),
        ToastError::Windows { hresult } => Detail::Number(hresult.into()),
    }
}

pub fn task_code(error: TaskError) -> Detail<'static> {
    match error {
        TaskError::Windows { hresult } => Detail::Number(hresult.into()),
        _ => Detail::Text("Task"),
    }
}

/// A job without a display. Nobody can press anything.
struct Quiet<'a>(&'a dyn Fn() -> bool);

impl Progress for Quiet<'_> {
    fn step(&self, _: Step) {}

    fn cancelled(&self) -> bool {
        (self.0)()
    }

    fn says_signed_in(&self) -> bool {
        false
    }
}

/// The saved Steam accounts with their end dates as they are now.
#[derive(Default)]
struct SteamNow {
    accounts: Vec<Account>,
    /// Steam's own pictures, by the ID of the account.
    pictures: Vec<(String, PathBuf)>,
}

impl SteamNow {
    /// Nothing if Steam is not on this PC any more.
    fn read(system: &dyn System, jobs: &Jobs, launchers: &Launchers) -> Result<Option<Self>> {
        let steam = launchers.iter().find(|launcher| launcher.key() == STEAM);
        let Some(steam) = steam.filter(|steam| steam.find().is_some()) else {
            return Ok(None);
        };
        jobs.list(&**steam)?;
        let mut accounts = jobs.accounts.read()?.of(STEAM).to_vec();
        move_dates(system, &mut accounts);
        let known = steam.accounts().unwrap_or_default().into_iter();
        let pictures = known.filter_map(|known| match known.picture {
            Some(Picture::File(file)) => Some((known.id, file)),
            _ => None,
        });
        Ok(Some(Self {
            accounts,
            pictures: pictures.collect(),
        }))
    }

    fn all<'a>(&'a self, ids: &[String]) -> impl Iterator<Item = &'a Account> {
        ids.iter()
            .filter_map(|id| self.accounts.iter().find(|account| account.id == *id))
    }

    fn names(&self, ids: &[String]) -> Vec<&str> {
        self.all(ids).map(Account::shown_name).collect()
    }

    fn warning(
        &self,
        system: &dyn System,
        now: OffsetDateTime,
        due: &[String],
    ) -> Option<NoticeText> {
        let logins = self.all(due).map(|account| DueLogin {
            name: account.shown_name(),
            when: match account.ends {
                Some(ends) => LoginDue::Days {
                    days: days_left(ends, now).unwrap_or(0),
                    until: system.utc_to_local(ends).date(),
                },
                None => LoginDue::Unknown,
            },
        });
        texts::due_logins_notice(&logins.collect::<Vec<_>>())
    }

    /// Only for one account. The user's own picture comes first.
    fn picture_of(&self, jobs: &Jobs, ids: &[String]) -> Option<PathBuf> {
        let [id] = ids else {
            return None;
        };
        let account = self.accounts.iter().find(|account| account.id == *id)?;
        let own = || jobs.picture(STEAM, &account.file, true);
        let own = account.picture.then(own).filter(|file| file.is_file());
        own.or_else(|| {
            let mut pictures = self.pictures.iter();
            let (_, file) = pictures.find(|(of, _)| of == id)?;
            file.is_file().then(|| file.clone())
        })
    }
}

/// For check 4 of the design: `RASWITCHER_DAYS` lets the check see each end date that many days
/// earlier. The clock itself stays right, because the app compares it with the times in Steam's log.
#[cfg(feature = "demo")]
fn move_dates(system: &dyn System, accounts: &mut [Account]) {
    let days = system.variable("RASWITCHER_DAYS");
    let days = days.and_then(|days| days.parse().ok()).unwrap_or(0);
    for ends in accounts.iter_mut().filter_map(|a| a.ends.as_mut()) {
        *ends -= time::Duration::days(days);
    }
}

#[cfg(not(feature = "demo"))]
fn move_dates(_: &dyn System, _: &mut [Account]) {}

/// What a warning looks like, for the button in Settings. If no login is due, it shows the one that
/// ends first as if it had just become due. Nothing without a login that has an end date.
pub fn example(steam: &views::Launcher, warn_days: u32, clock: &dyn Clock) -> Option<NoticeText> {
    let now = clock.now();
    let warn_days = warn_days.min(RENEWABLE - 1);
    let mut near = steam.ending(now);
    let due = near.partition_point(|(_, days)| *days <= warn_days);
    near.truncate(due.max(1));
    let logins = near.iter().map(|(account, days)| {
        let days = (*days).min(warn_days);
        let until = now + time::Duration::days(days.into());
        DueLogin {
            name: account.shown_name(),
            when: LoginDue::Days {
                days,
                until: clock.utc_to_local(until).date(),
            },
        }
    });
    texts::due_logins_notice(&logins.collect::<Vec<_>>())
}
