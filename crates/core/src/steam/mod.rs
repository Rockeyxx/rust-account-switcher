//! Steam. It keeps the logins of all its accounts itself, so a switch only selects another one.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::accounts::{Account, Accounts};
use crate::error::{Problem, Result};
use crate::games::{self, Closes, ask_before_closing};
use crate::journal::{Before, Journal, Note};
use crate::launcher::{
    Confirmation, Forgotten, Found, How, Job, Known, Launcher, LoginNow, Offline, Picture, Saving,
    SignedIn, Step, Wish,
};
use crate::os::{Folder, Owner, Registry, System, Value};
use crate::settings::DataFile;
use crate::vault::random_name;

pub mod connect_cache;
pub mod daily;
pub mod end_dates;
pub mod library;
pub mod local_config;
pub mod login_users;
pub mod process;
pub mod renew;
pub mod root;
pub mod vdf;

use connect_cache::ConnectCache;
use end_dates::{Event, History, LogEnd, Number, Saved, number_of};
use login_users::{LoginUsers, User};
use process::{PAUSE, UpdateLog, Watch};

pub(crate) const KEY: &str = "Steam";
const AUTO_LOGIN_USER: &str = "AutoLoginUser";
const LOGS_ON_WITHIN: Duration = Duration::from_secs(60);

pub struct Steam {
    system: Arc<dyn System>,
    /// The app's own list. Only the removed accounts are read from it.
    accounts: DataFile<Accounts>,
    journal: Journal,
    /// The program that the user has chosen.
    chosen: Option<PathBuf>,
    opened: Option<Opened>,
}

/// Steam since the app has started it.
struct Opened {
    /// Nothing if the logs could not be read. Then no sign-in can be noticed.
    logs: Option<(LogEnd, UpdateLog)>,
    watch: Option<Watch>,
}

impl Steam {
    /// `app` is the folder of the app, such as `%LocalAppData%\RASwitcher`.
    pub fn new(system: Arc<dyn System>, app: &Path, chosen: Option<PathBuf>) -> Self {
        Self {
            system,
            accounts: DataFile::new(app, "accounts"),
            journal: Journal::new(app),
            chosen,
            opened: None,
        }
    }

    fn steam(&self) -> Result<Found> {
        Ok(self.find().ok_or(Problem::LauncherNotFound)?)
    }

    fn local_vdf(&self) -> Option<PathBuf> {
        let local = self.system.folder(Folder::Local)?;
        Some(local.join("Steam").join("local.vdf"))
    }

    /// Nothing if the app cannot say anything about the saved logins.
    fn logins(&self) -> Option<ConnectCache> {
        ConnectCache::read(&self.local_vdf()?).ok()?
    }

    fn histories(&self, steam: &Found) -> Result<BTreeMap<Number, History>> {
        end_dates::read(&steam.folder, &*self.system)
    }

    fn auto_login(&self) -> Result<Option<String>> {
        Ok(match self.system.value(&root::key(), AUTO_LOGIN_USER)? {
            Some(Value::Text(login)) if !login.is_empty() => Some(login),
            _ => None,
        })
    }

    // Removed accounts

    /// Deletes these accounts from Steam's files. Steam has to be closed.
    fn take_out(&self, steam: &Found, accounts: &[Account]) -> Result<()> {
        let list = LoginUsers::read(&steam.folder)?;
        let logins = accounts.iter().filter_map(|a| list.login_name(a));
        if let Some(path) = self.local_vdf()
            && let Some(cache) = ConnectCache::read(&path)?
        {
            keep_time(&path, || cache.remove(logins))?;
        }
        let mut left = list.clone();
        for account in accounts {
            left = left.without(&account.id)?;
        }
        if left == list {
            return Ok(());
        }
        keep_time(&root::login_users(&steam.folder), || {
            left.write(&steam.folder)
        })
    }

    /// The accounts that were removed while Steam ran, and that nobody has used since.
    fn removed(&self, steam: &Found) -> Result<Vec<Account>> {
        let mut accounts = self.accounts.read()?.of(KEY).to_vec();
        accounts.retain(|account| account.removed_at.is_some());
        if !accounts.is_empty() {
            let histories = self.histories(steam)?;
            let signed_in = self.signed_in()?;
            accounts.retain(|account| !is_back(account, &histories, &signed_in));
        }
        Ok(accounts)
    }

    /// Finishes the removal in the app's list, if Steam is closed or has lost the accounts already.
    fn finish_removals(&self, steam: &Found, saved: &mut Vec<Account>) -> Result<()> {
        let is_removed = |account: &Account| account.removed_at.is_some();
        if !saved.iter().any(is_removed) {
            return Ok(());
        }
        // Without the lock, a job that runs now could write the same files. The next time is early
        // enough.
        if let Ok(Some(_guard)) = self.system.begin_job()
            && process::programs(&*self.system, steam)?.is_empty()
            // After an interrupted job, the previous account has to come back first.
            && matches!(self.journal.read(), Ok(None))
            // `saved` can be older than a job that has just ended.
            && let Ok(removed) = self.removed(steam)
        {
            // If a file is locked, the accounts stay hidden, and it is tried again.
            let _ = self.take_out(steam, &removed);
            if !process::programs(&*self.system, steam)?.is_empty() {
                // It has started meanwhile, and can write the accounts back.
                return Ok(());
            }
        }
        let list = LoginUsers::read(&steam.folder)?;
        let logins = match self.local_vdf() {
            Some(path) if !path.exists() => None,
            _ => match self.logins() {
                Some(logins) => Some(logins),
                // A login that nobody can see now must not be forgotten.
                None => return Ok(()),
            },
        };
        saved.retain(|account| {
            let has_login = |cache: &ConnectCache| cache.checksum(&account.login).is_some();
            !is_removed(account)
                || list.find(&account.id).is_some()
                || logins.as_ref().is_some_and(has_login)
        });
        Ok(())
    }

    // What Steam has written since its start

    fn look_after(&mut self) -> Result<()> {
        let steam = self.steam()?;
        let system = &*self.system;
        if let Some(opened) = &mut self.opened
            && let Some(watch) = &mut opened.watch
        {
            watch.look(system, process::is_open(system, &steam)?)?;
            if watch.is_over(system.now()) {
                opened.watch = None;
            }
        }
        Ok(())
    }

    /// Nobody waits for the account on the way back, so the rest of the watch happens here.
    fn watch_to_the_end(&mut self) -> Result<()> {
        while self.is_watched() && self.answers()?.is_empty() {
            self.system.sleep(PAUSE);
            self.look_after()?;
        }
        Ok(())
    }

    fn is_watched(&self) -> bool {
        self.opened.as_ref().is_some_and(|o| o.watch.is_some())
    }

    /// The watch must not start Steam again after the user has closed it.
    fn stop_watch(&mut self) {
        if let Some(opened) = &mut self.opened {
            opened.watch = None;
        }
    }

    /// The accounts that Steam has signed in or refused since its start, in order.
    fn answers(&self) -> Result<Vec<(Number, Event)>> {
        let logs = self.opened.as_ref().and_then(|o| o.logs.as_ref());
        let Some((log, _)) = logs else {
            return Ok(Vec::new());
        };
        let mut events = log.events_since(&self.steam()?.folder)?;
        events.retain(|(_, event)| matches!(event, Event::LoggedOn | Event::Refused));
        Ok(events)
    }

    fn last_answer(&self, id: &str) -> Result<Option<Event>> {
        let answers = self.answers()?.into_iter().rev();
        let mut of_account = answers.filter(|(number, _)| Some(*number) == number_of(id));
        Ok(of_account.next().map(|(_, event)| event))
    }

    fn updates_itself(&self) -> Result<bool> {
        match self.opened.as_ref().and_then(|o| o.logs.as_ref()) {
            Some((_, updates)) => updates.update_runs(),
            None => Ok(false),
        }
    }
}

impl Launcher for Steam {
    fn key(&self) -> &str {
        KEY
    }

    fn find(&self) -> Option<Found> {
        root::find(&*self.system, &*self.system, self.chosen.as_deref())
    }

    fn accounts(&self) -> Result<Vec<Known>> {
        let Some(steam) = self.find() else {
            return Ok(Vec::new());
        };
        let list = LoginUsers::read(&steam.folder)?;
        Ok(list.users().iter().map(|u| known(&steam, u)).collect())
    }

    fn signed_in(&self) -> Result<SignedIn> {
        let Some(steam) = self.find() else {
            return Ok(SignedIn::Nobody);
        };
        let list = LoginUsers::read(&steam.folder)?;
        let user = match list.selected() {
            Some(user) => Some(user),
            // Steam's list marks nobody, or more than one.
            None => self.auto_login()?.and_then(|login| {
                let mut users = list.users().into_iter();
                users.find(|user| user.login().eq_ignore_ascii_case(&login))
            }),
        };
        Ok(match user {
            Some(user) if self.last_answer(user.id())? != Some(Event::Refused) => {
                SignedIn::Account(known(&steam, &user))
            }
            _ => SignedIn::Nobody,
        })
    }

    fn is_open(&self) -> Result<bool> {
        match self.find() {
            Some(steam) => process::is_open(&*self.system, &steam),
            None => Ok(false),
        }
    }

    /// `write` needs three files and the registry, and `signed_in` reads two of them. The logins
    /// themselves stay in Steam's files, so the question costs nothing more.
    fn can_name_half_a_login(&self) -> bool {
        true
    }

    /// Also adds the accounts that Steam knows and the app does not, and finishes the removal of
    /// others.
    fn refresh(&self, saved: &mut Vec<Account>) -> Result<()> {
        let Some(steam) = self.find() else {
            return Ok(());
        };
        // The logins first: Steam logs a sign-in before it saves the new login, so the reason for a
        // new one is always in the logs that are read afterwards.
        let logins = self.logins();
        // Without the logs a renewal could not be told from another change, so nothing is noted.
        let histories = self.histories(&steam).ok();
        if let Some(histories) = &histories {
            let signed_in = self.signed_in()?;
            for account in saved.iter_mut() {
                if is_back(account, histories, &signed_in) {
                    account.removed_at = None;
                }
            }
            self.finish_removals(&steam, saved)?;
        }

        let list = LoginUsers::read(&steam.folder)?;
        for user in list.users() {
            let known = known(&steam, &user);
            match saved.iter_mut().find(|account| account.id == known.id) {
                Some(account) => account.update(&known),
                None => saved.push(Account {
                    file: random_name()?,
                    ..Account::from_known(&known)
                }),
            }
        }
        let Some(histories) = histories else {
            return Ok(());
        };
        let file = self.local_vdf();
        let has_no_file = file.is_some_and(|file| matches!(file.try_exists(), Ok(false)));
        for account in saved {
            let login = match (&logins, list.login_name(account)) {
                // Without a row in the list and a file with logins, Steam can only ask for the
                // password.
                (None, _) if has_no_file && list.find(&account.id).is_none() => Saved::Missing,
                (Some(logins), Some(login)) => {
                    logins.checksum(login).map_or(Saved::Missing, Saved::There)
                }
                _ => Saved::Unknown,
            };
            let remembered = list
                .find(&account.id)
                .is_none_or(|user| is_remembered(&user));
            let history = history(&histories, &account.id);
            end_dates::update(account, &history, login, remembered, self.system.now());
        }
        Ok(())
    }

    fn login_now(&self, account: &Account) -> Result<LoginNow> {
        let steam = self.steam()?;
        let list = LoginUsers::read(&steam.folder)?;
        let login = list.login_name(account).unwrap_or(&account.login);
        let entry = self.logins().and_then(|logins| logins.checksum(login));
        let mut ends = None;
        if let Some((log, _)) = self.opened.as_ref().and_then(|o| o.logs.as_ref()) {
            for (number, event) in log.events_since(&steam.folder)? {
                if let Event::Uses(local) = event
                    && Some(number) == number_of(&account.id)
                {
                    ends = Some(self.system.local_to_utc(local));
                }
            }
        }
        Ok(LoginNow { entry, ends })
    }

    fn check(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()> {
        let steam = self.steam()?;
        let programs = process::programs(&*self.system, &steam)?;
        if programs.iter().any(|p| p.owner == Owner::OtherUser) {
            return Err(Problem::OpenForOtherUser.into());
        }
        let list = LoginUsers::read(&steam.folder)?;
        if let Some(target) = target {
            let login = list.login_name(target).ok_or(Problem::LoginUnusable)?;
            if self.logins().is_some_and(|l| l.checksum(login).is_none()) {
                return Err(Problem::LoginUnusable.into());
            }
            match job.how {
                // Without its servers Steam cannot say that a login has ended.
                How::Wish(Wish::OfflineMode) if daily::has_ended(target, self.system.now()) => {
                    return Err(Problem::LoginUnusable.into());
                }
                How::Wish(Wish::Appear(status)) => {
                    let can_be_set =
                        local_config::can_set_status(&steam.folder, &target.id, status);
                    can_be_set.or_else(|_| job.answers.ask(Problem::StatusNotSet))?;
                }
                _ => {}
            }
        }
        if !programs.iter().any(|p| p.owner == Owner::User) {
            return Ok(());
        }
        let closes = Closes {
            kind: games::Kind::Steam,
            names: &process::names(),
            folder: &steam.folder,
        };
        ask_before_closing(&*self.system, closes, &[], job.answers)?;
        let mut own = programs.iter().filter(|p| p.owner == Owner::User);
        if own.any(|p| self.system.needs_administrator_to_end(p.id)) {
            return Err(Problem::RunsAsAdministrator.into());
        }
        Ok(())
    }

    fn close(&mut self, job: &Job<'_>) -> Result<()> {
        self.opened = None;
        process::close(&*self.system, &self.steam()?, job.progress)
    }

    fn save_current(&mut self, into: &Account, _saving: Saving, _job: &Job<'_>) -> Result<Known> {
        let steam = self.steam()?;
        let list = LoginUsers::read(&steam.folder)?;
        let user = list.find(&into.id);
        Ok(user.map_or_else(
            || Known {
                id: into.id.clone(),
                ..Known::default()
            },
            |user| known(&steam, &user),
        ))
    }

    fn before(&self) -> Result<Before> {
        Ok([(AUTO_LOGIN_USER.into(), self.auto_login()?)].into())
    }

    fn write(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()> {
        let steam = self.steam()?;
        // Before the login, or a switch that ends in between could start the account with a status
        // that the user does not want.
        if let (How::Wish(Wish::Appear(status)), Some(target)) = (job.how, target) {
            let set = local_config::set_status(&steam.folder, &target.id, status);
            set.or_else(|_| job.answers.ask(Problem::StatusNotSet))?;
        }
        // If this fails, the switch goes on. The accounts stay hidden, and it is tried again.
        if let Ok(mut removed) = self.removed(&steam) {
            removed.retain(|account| target.is_none_or(|target| target.id != account.id));
            if !removed.is_empty() {
                let _ = self.take_out(&steam, &removed);
            }
        }
        let list = LoginUsers::read(&steam.folder)?;
        let login = target.and_then(|target| list.login_name(target));
        let mut selected = list.select(target)?;
        if let Some(target) = target {
            let as_it_is = || list.find(&target.id).map(User::offline);
            let offline = match job.how {
                How::Wish(Wish::OfflineMode) => Some(Offline {
                    wanted: true,
                    without_question: true,
                }),
                How::AsBefore(before) => before.or_else(as_it_is),
                How::Usual | How::Wish(_) => None,
            };
            if let Some(offline) = offline {
                selected = selected.with_offline(&target.id, offline)?;
            }
        }
        keep_time(&root::login_users(&steam.folder), || {
            selected.write(&steam.folder)
        })?;
        // If this fails, Steam only asks which account to use. The account is set all the same.
        let _ = keep_time(&config(&steam), || login_users::hide_chooser(&steam.folder));
        write_auto_login(&*self.system, login.unwrap_or_default())
    }

    fn start(&mut self, quietly: bool, _job: &Job<'_>) -> Result<()> {
        let steam = self.steam()?;
        let system = &*self.system;
        let ran = process::is_open(system, &steam)?;
        // The account is set already, so a log that cannot be read must not stop the start.
        let logs = LogEnd::now(&steam.folder)
            .and_then(|log| Ok((log, UpdateLog::from_now(&steam.folder)?)));
        self.opened = None;
        let watch = process::start(system, &steam, quietly)?;
        self.opened = Some(Opened {
            logs: logs.ok(),
            watch: (!ran).then_some(watch),
        });
        Ok(())
    }

    fn new_sign_in(&mut self, _job: &Job<'_>) -> Result<Option<Known>> {
        self.look_after()?;
        // Only the last answer to each account counts. Steam can refuse another one after it.
        let mut seen = BTreeSet::new();
        let mut newest = self.answers()?.into_iter().rev();
        let logon =
            newest.find(|(number, event)| seen.insert(*number) && *event == Event::LoggedOn);
        let Some((number, _)) = logon else {
            return Ok(None);
        };
        // Steam can log the sign-in before it writes the account into its list.
        let steam = self.steam()?;
        let list = LoginUsers::read(&steam.folder)?;
        let mut users = list.users().into_iter();
        let user = users.find(|user| number_of(user.id()) == Some(number));
        Ok(user.map(|user| known(&steam, &user)))
    }

    fn confirm(&mut self, target: &Account, job: &Job<'_>) -> Result<Confirmation> {
        if job.how == How::Wish(Wish::OfflineMode) {
            // No logon ends the watch here.
            while self.is_watched() && !process::has_windows(&*self.system, &self.steam()?)? {
                self.system.sleep(PAUSE);
                self.look_after()?;
            }
            self.stop_watch();
            return Ok(Confirmation::NotConfirmed);
        }
        let mut end = self.system.now() + LOGS_ON_WITHIN;
        let mut updates = false;
        loop {
            let confirmation = match self.last_answer(&target.id)? {
                Some(Event::LoggedOn) => Some(Confirmation::Confirmed),
                Some(Event::Refused) => Some(Confirmation::Refused),
                _ if self.system.now() >= end => Some(Confirmation::NotConfirmed),
                _ if updates && job.progress.cancelled() => Some(Confirmation::NotConfirmed),
                _ => None,
            };
            if let Some(confirmation) = confirmation {
                self.stop_watch();
                return Ok(confirmation);
            }
            let updated = std::mem::replace(&mut updates, self.updates_itself()?);
            if updates {
                // The log of an update that broke off never names its end.
                if self.is_open()? {
                    end = self.system.now() + LOGS_ON_WITHIN;
                }
            } else {
                self.look_after()?;
            }
            match (updated, updates) {
                (false, true) => job.progress.step(Step::WaitingForUpdate),
                (true, false) => job.progress.step(Step::Confirming),
                _ => {}
            }
            self.system.sleep(PAUSE);
        }
    }

    fn start_game(&mut self, number: u32) -> Result<()> {
        process::start_game(&*self.system, &self.steam()?, number)
    }

    fn finish(&mut self, _settled: bool) -> Result<()> {
        let watched = self.watch_to_the_end();
        self.opened = None;
        watched
    }

    fn used_since(&self, note: &Note) -> Result<bool> {
        if self.is_open()? {
            return Ok(true);
        }
        let steam = self.steam()?;
        let files = [root::login_users(&steam.folder), config(&steam)];
        for file in files.into_iter().chain(self.local_vdf()) {
            if changed_at(&file).is_some_and(|at| at > SystemTime::from(note.started)) {
                return Ok(true);
            }
        }
        let list = LoginUsers::read(&steam.folder)?;
        let new = note.target.as_ref().and_then(|t| list.login_name(t));
        let old = note.before.get(AUTO_LOGIN_USER).cloned().flatten();
        let now = self.auto_login()?;
        Ok(now != old && now.as_deref() != new)
    }

    fn forget(&mut self, account: &Account) -> Result<Forgotten> {
        let steam = self.steam()?;
        if !process::programs(&*self.system, &steam)?.is_empty() {
            return Ok(Forgotten::WhenClosed);
        }
        self.take_out(&steam, std::slice::from_ref(account))?;
        if !process::programs(&*self.system, &steam)?.is_empty() {
            // It has started meanwhile, and can write the account back.
            return Ok(Forgotten::WhenClosed);
        }
        Ok(Forgotten::Gone)
    }
}

fn known(steam: &Found, user: &User<'_>) -> Known {
    let pictures = steam.folder.join("config").join("avatarcache");
    let picture = pictures.join(format!("{}.png", user.id()));
    Known {
        id: user.id().into(),
        login: user.login().trim().into(),
        name: user.name().into(),
        picture: picture.is_file().then_some(Picture::File(picture)),
        not_remembered: !is_remembered(user),
        offline: Some(user.offline()),
        ..Known::default()
    }
}

fn is_remembered(user: &User<'_>) -> bool {
    user.text("RememberPassword").trim() != "0"
}

fn history(histories: &BTreeMap<Number, History>, id: &str) -> History {
    let history = number_of(id).and_then(|number| histories.get(&number));
    history.copied().unwrap_or_default()
}

/// Whether somebody has signed in to an account after it was removed here. The signed-in account
/// cannot be removed, so it is back as well, even if Steam was offline and has logged nothing.
fn is_back(account: &Account, histories: &BTreeMap<Number, History>, signed_in: &SignedIn) -> bool {
    let Some(removed) = account.removed_at else {
        return false;
    };
    // The log knows only whole seconds.
    let removed = removed.replace_nanosecond(0).unwrap_or(removed);
    let logon = history(histories, &account.id).last_logon();
    logon.is_some_and(|logon| logon >= removed)
        || matches!(signed_in, SignedIn::Account(known) if known.id == account.id)
}

fn config(steam: &Found) -> PathBuf {
    steam.folder.join("config").join("config.vdf")
}

fn changed_at(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

/// Gives the file its old time again after a change, or `used_since` would take the change for a use
/// of Steam. If that does not work, the app only asks one question too many.
fn keep_time(file: &Path, change: impl FnOnce() -> Result<()>) -> Result<()> {
    let before = changed_at(file);
    change()?;
    if let Some(before) = before
        && changed_at(file) != Some(before)
    {
        let _ = File::options()
            .write(true)
            .open(file)
            .and_then(|file| file.set_modified(before));
    }
    Ok(())
}

/// Tells Steam which account to sign in at its next start. Without a name it asks for a sign-in.
pub fn write_auto_login(registry: &dyn Registry, login: &str) -> Result<()> {
    let key = root::key();
    if login.is_empty() {
        registry.delete_value(&key, AUTO_LOGIN_USER)?;
    } else {
        registry.set_value(&key, AUTO_LOGIN_USER, &Value::Text(login.into()))?;
    }
    registry.set_value(&key, "RememberPassword", &Value::Dword(1))
}
