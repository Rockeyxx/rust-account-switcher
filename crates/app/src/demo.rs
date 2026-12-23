//! Made-up accounts for `--demo` with drawn pictures, and jobs that only wait.

use std::{
    io::Cursor,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use raswitcher_core::{
    error::{Error, Problem, Result},
    launcher::{self, Confirmation, KEYS, Progress, Step},
    os::Clock,
    recipe::{catalog::shown_name, install::successor},
    steam::library::Game,
};
use slint::ComponentHandle;
use time::{Date, Duration as Days, Month, OffsetDateTime};

use crate::{
    clock::PcClock,
    pictures::Picture,
    ui::State,
    update::{self, Version},
    views::{
        Account, Content, Kind, LIFE, Launcher, LauncherEntry, RENEWABLE, Settings, launcher_icon,
    },
    window::Window,
    worker::{
        Address, Backend, Done, Imported, Job, KnownAccount, NewLogin, Report, Stopped, Talk, Task,
        TcnoAccount, TcnoId, TcnoList, TcnoState, Wish,
    },
};

macro_rules! drawn {
    ($name:literal) => {
        Picture::Drawn(include_str!(concat!("../assets/demo/", $name, ".svg")))
    };
}

const BEAR: Picture = drawn!("bear");
const JELLYFISH: Picture = drawn!("jellyfish");
const NIGHT: Picture = drawn!("night");
const TIGER: Picture = drawn!("tiger");
const CAR: Picture = drawn!("car");
const WALRUS: Picture = drawn!("walrus");
const CAMERA: Picture = drawn!("camera");
const COYOTE: Picture = drawn!("coyote");
const BULLDOG: Picture = drawn!("bulldog");
const MACAQUE: Picture = drawn!("macaque");
const VULTURE: Picture = drawn!("vulture");
const BLANKET: Picture = drawn!("blanket");
const PUG: Picture = drawn!("pug");
const LIONESS: Picture = drawn!("lioness");

/// The made-up user signs in to one of these. If all are here, the first one signs in again.
const NEWCOMERS: [(&str, &str, Option<Picture>); 4] = [
    ("Lioness", "lioness_7", Some(LIONESS)),
    ("Night owl", "night_owl", Some(NIGHT)),
    ("Raccoon", "raccoon_3", None),
    ("Buffalo", "buffalo_12", None),
];
/// What the made-up picture dialog returns, one after the other.
const FILES: [Picture; 4] = [BEAR, CAMERA, PUG, BLANKET];

/// The Microsoft accounts that Windows already knows in the mockup.
const KNOWN_MAILS: [(&str, &str, Option<Picture>); 3] = [
    ("puid-grizzly", "grizzly@example.com", None),
    ("puid-home", "home@example.com", None),
    ("puid-lioness", "lioness@example.com", Some(LIONESS)),
];

/// The accounts saved in TcNo in the mockup.
const TCNO_ACCOUNTS: [(&str, &str, &str, &str, TcnoState); 6] = [
    (
        "Epic Games",
        "0",
        "Coyote",
        "Yesterday",
        TcnoState::AlreadyHere,
    ),
    (
        "Epic Games",
        "1",
        "Raccoon",
        "2 months ago",
        TcnoState::Ready,
    ),
    (
        "Riot Games",
        "2",
        "macaque#EUW",
        "Last week",
        TcnoState::AlreadyHere,
    ),
    (
        "Riot Games",
        "3",
        "night owl#EUW",
        "Last month",
        TcnoState::Ready,
    ),
    ("Ubisoft", "4", "Grizzly", "3 months ago", TcnoState::Ready),
    (
        "GOG Galaxy",
        "5",
        "Buffalo",
        "5 months ago",
        TcnoState::Ready,
    ),
];

struct Store {
    content: Content,
    /// Accounts and stats of launchers that are currently turned off.
    hidden: Vec<Launcher>,
    known: Vec<(String, String, Option<Picture>)>,
    tcno: Vec<TcnoAccount>,
}

pub struct Demo {
    store: Mutex<Store>,
    clock: PcClock,
    /// How long one second of a job takes.
    second: Duration,
    /// How long a switch waits while it writes the login.
    pause: Duration,
    chosen: AtomicUsize,
}

impl Demo {
    /// The 30 accounts of the demo.
    pub fn accounts() -> Self {
        Self::new(accounts)
    }

    /// Exactly the accounts of the mockup, to compare the two.
    pub fn mockup() -> Self {
        Self::new(mockup)
    }

    pub fn new(content: impl Fn(OffsetDateTime) -> Content) -> Self {
        let clock = PcClock::new(0);
        let content = content(clock.now());
        Self {
            store: Mutex::new(Store {
                content,
                hidden: Vec::new(),
                known: KNOWN_MAILS
                    .into_iter()
                    .map(|(id, mail, pic)| (id.into(), mail.into(), pic))
                    .collect(),
                tcno: TCNO_ACCOUNTS
                    .into_iter()
                    .map(|(launcher, id, name, used, state)| TcnoAccount {
                        launcher: launcher.into(),
                        launcher_name: shown_name(launcher).into(),
                        id: id.into(),
                        name: name.into(),
                        used: used.into(),
                        state,
                    })
                    .collect(),
            }),
            clock,
            second: Duration::from_secs(1),
            pause: Duration::ZERO,
            chosen: AtomicUsize::new(0),
        }
    }

    /// Adds long, Arabic and emoji addresses for screenshot checks.
    #[must_use]
    pub fn with_edge_known(self) -> Self {
        let mut store = self.store();
        for (id, mail) in [
            (
                "puid-long",
                "a.very.long.microsoft.account.address.for.testing@example.com",
            ),
            ("puid-ar", "دب@example.com"),
            ("puid-emoji", "🐻bear@example.com"),
        ] {
            store.known.push((id.into(), mail.into(), None));
        }
        drop(store);
        self
    }

    /// Adds long, Arabic, emoji and NeedsSignIn import rows for screenshot checks.
    #[must_use]
    pub fn with_edge_import(self) -> Self {
        let mut store = self.store();
        for (launcher, id, name, used, state) in [
            (
                "Epic Games",
                "long",
                "The account with the very longest TcNo name",
                "4 months ago",
                TcnoState::Ready,
            ),
            (
                "Riot Games",
                "ar",
                "دب رمادي#EUW",
                "Last month",
                TcnoState::Ready,
            ),
            ("Steam", "emoji", "🐻 Bear cub", "", TcnoState::NeedsSignIn),
        ] {
            store.tcno.push(TcnoAccount {
                launcher: launcher.into(),
                launcher_name: shown_name(launcher).into(),
                id: id.into(),
                name: name.into(),
                used: used.into(),
                state,
            });
        }
        drop(store);
        self
    }

    /// Reads the two variables that the checks of the design use.
    #[must_use]
    pub fn with_variables(mut self) -> Self {
        let number = |name| std::env::var(name).ok().and_then(|text| text.parse().ok());
        self.clock = PcClock::new(number("RASWITCHER_DAYS").unwrap_or(0));
        if std::env::var_os("RASWITCHER_PAUSE").is_some() {
            self.pause = Duration::from_secs(30);
        }
        self
    }

    /// Makes one second of a job take this long.
    #[must_use]
    pub fn with_second(mut self, second: Duration) -> Self {
        self.second = second;
        self
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, launcher: &str, change: impl FnOnce(&mut Launcher) -> T) -> Result<T> {
        let mut store = self.store();
        let found = store
            .content
            .launchers
            .iter_mut()
            .find(|l| l.id == launcher);
        found.map(change).ok_or(Problem::LauncherNotFound.into())
    }

    fn change_account(&self, address: &Address, change: impl FnOnce(&mut Account)) -> Result<()> {
        self.change(&address.launcher, |launcher| {
            let mut accounts = launcher.accounts.iter_mut();
            accounts.find(|a| a.id == address.account).map(change);
        })
    }

    pub fn remove(&self, address: &Address) -> Result<()> {
        self.change(&address.launcher, |launcher| {
            launcher.accounts.retain(|a| a.id != address.account);
        })
    }

    /// Waits as long as the step takes in the mockup.
    fn pass(&self, step: Step, task: &Task) {
        thread::sleep(self.second.mul_f64(step_seconds(step, task)));
        if step == Step::Writing {
            thread::sleep(self.pause);
        }
    }

    fn record_switch(
        &self,
        launcher: &Launcher,
        task: &Task,
        id: &str,
        confirmation: Confirmation,
    ) -> Result<()> {
        if confirmation != Confirmation::Confirmed || !matches!(task, Task::Switch(_, _)) {
            return Ok(());
        }
        if !self
            .store()
            .content
            .settings
            .is_none_or(|settings| settings.stats)
        {
            return Ok(());
        }
        let seconds: f64 = launcher
            .steps(task)
            .iter()
            .map(|&step| step_seconds(step, task))
            .sum();
        self.change(&launcher.id, |current| {
            current.switches += 1;
            current.switch_seconds += seconds;
            if let Some(account) = current.accounts.iter_mut().find(|a| a.id == id) {
                account.uses += 1;
            }
        })
    }

    /// The made-up user needs a while to sign in. Says no if Cancel was pressed.
    fn sign_in(&self, kind: Kind, talk: &Talk) -> bool {
        let ready = Instant::now() + self.second.mul_f64(2.6);
        loop {
            let left = ready.saturating_duration_since(Instant::now());
            // For the 27 launchers the app cannot see a sign-in, so it waits for the button.
            let button = left.is_zero() && kind.copies_logins();
            let limit = if button {
                Duration::from_secs(60)
            } else {
                left
            };
            match talk.wait(limit) {
                Some(Wish::Cancel) => return false,
                Some(Wish::SignedIn) if left.is_zero() => return true,
                Some(Wish::SignedIn) => talk.step(Step::NoLoginYet),
                None if !kind.copies_logins() => return true,
                None => {}
            }
        }
    }

    fn import(&self, chosen: &[TcnoId], talk: &Talk) -> Result<Imported> {
        let mut imported = Imported::default();
        for (at, id) in chosen.iter().enumerate() {
            talk.report(Report::Copying(at));
            thread::sleep(self.second.mul_f64(0.45));
            let mut store = self.store();
            let found = store.tcno.iter_mut().find(|account| account.is(id));
            let Some(found) = found.filter(|account| account.state == TcnoState::Ready) else {
                imported.failed.push(id.clone());
                continue;
            };
            found.state = TcnoState::AlreadyHere;
            let (name, launcher) = (found.name.clone(), found.launcher_name.clone());
            let entries = &mut store.content.all_launchers;
            let Some(entry) = entries.iter_mut().find(|entry| entry.name == launcher) else {
                imported.failed.push(id.clone());
                continue;
            };
            entry.shown = true;
            let (key, icon) = (entry.id.clone(), entry.icon);
            reveal_launcher(&mut store, &key, launcher, icon);
            drop(store);
            self.change(&key, |launcher| {
                let id = format!("tcno-{}", launcher.accounts.len() + 1);
                launcher.accounts.push(account(&id, &name, &name));
            })?;
            imported.launcher.get_or_insert(key);
        }
        Ok(imported)
    }

    fn renew(&self, launcher: &Launcher, due: &[String], talk: &Talk, task: &Task) -> Result<Done> {
        let until = end_of(LIFE.into(), self.clock.now());
        for id in due {
            talk.report(Report::Account(id.clone()));
            for step in [Step::Starting, Step::Confirming] {
                talk.step(step);
                self.pass(step, task);
            }
            let address = Address {
                launcher: launcher.id.clone(),
                account: id.clone(),
            };
            self.change_account(&address, |account| account.ends = Some(until))?;
        }
        talk.step(Step::GoingBack);
        self.pass(Step::GoingBack, task);
        Ok(Done::Renewed {
            until,
            renewed: due.to_vec(),
            not_needed: vec![],
            failed: vec![],
            refused: vec![],
            early: None,
        })
    }

    /// Saves the account that has signed in and says which one it is.
    fn add(&self, launcher: &str) -> Result<NewLogin> {
        let now = self.clock.now();
        self.change(launcher, |launcher| {
            let mail = launcher.kind.uses_windows_accounts();
            let logins = NEWCOMERS.map(|(_, login, _)| match login.split_once('_') {
                Some((name, _)) if mail => format!("{name}@example.com"),
                _ => login.to_owned(),
            });
            let known = |login: &String| launcher.accounts.iter().any(|a| a.login == *login);
            let place = logins.iter().position(|login| !known(login)).unwrap_or(0);
            let login = &logins[place];
            let (name, _, picture) = NEWCOMERS[place].clone();
            let ends = (launcher.kind == Kind::Steam).then(|| end_of(LIFE.into(), now));
            let same = |account: &&mut Account| account.login == *login;
            let is_new = !known(login);
            let id = if let Some(account) = launcher.accounts.iter_mut().find(same) {
                account.last_used = Some(now);
                account.ends = ends;
                account.id.clone()
            } else {
                let id = format!("new{}", launcher.accounts.len());
                launcher.accounts.push(Account {
                    picture,
                    ends,
                    last_used: Some(now),
                    ..account(&id, name, login)
                });
                id
            };
            launcher.signed_in = Some(id.clone());
            NewLogin {
                account: id,
                is_new,
                ..NewLogin::default()
            }
        })
    }

    fn set_signed_in(&self, launcher: &str, id: &str) -> Result<()> {
        let now = self.clock.now();
        self.change(launcher, |launcher| {
            launcher.signed_in = Some(id.to_owned());
            let steam = launcher.kind == Kind::Steam;
            let Some(account) = launcher.accounts.iter_mut().find(|a| a.id == id) else {
                return;
            };
            account.last_used = Some(now);
            // Steam renews a login in its last 60 days.
            if steam
                && account
                    .ends
                    .is_none_or(|end| end < now + Days::days(RENEWABLE.into()))
            {
                account.ends = Some(end_of(i64::from(LIFE) - 1, now));
            }
        })
    }
}

impl Backend for Demo {
    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn content(&self) -> Content {
        self.store().content.clone()
    }

    fn relabel(
        &self,
        address: &Address,
        label: Option<String>,
        picture: Option<Picture>,
    ) -> Result<()> {
        self.change_account(address, |account| {
            account.label = label;
            account.own_picture = picture;
        })
    }

    fn save_settings(&self, settings: Settings) -> Result<()> {
        self.store().content.settings = Some(settings);
        Ok(())
    }

    fn clear_stats(&self) -> Result<()> {
        let mut store = self.store();
        store.content.clear_stats(self.clock.now().date());
        store.hidden.iter_mut().for_each(Launcher::clear_stats);
        Ok(())
    }

    fn show_launcher(&self, id: &str, shown: bool) -> Result<()> {
        let mut store = self.store();
        if !shown && !store.content.can_hide_launcher() {
            return Ok(());
        }
        let Some(entry) = store.content.all_launchers.iter_mut().find(|e| e.id == id) else {
            return Err(Problem::LauncherNotFound.into());
        };
        if !entry.found || entry.shown == shown {
            return Ok(());
        }
        entry.shown = shown;
        let (name, icon) = (entry.name.clone(), entry.icon);
        if shown {
            reveal_launcher(&mut store, id, name, icon);
        } else if let Some(at) = store.content.launchers.iter().position(|l| l.id == id) {
            let removed = store.content.launchers.remove(at);
            store.hidden.push(removed);
        }
        Ok(())
    }

    fn choose_launcher_program(&self, id: &str) -> Result<bool> {
        let mut store = self.store();
        let Some(entry) = store.content.all_launchers.iter_mut().find(|e| e.id == id) else {
            return Err(Problem::LauncherNotFound.into());
        };
        entry.found = true;
        entry.shown = true;
        let (name, icon) = (entry.name.clone(), entry.icon);
        reveal_launcher(&mut store, id, name, icon);
        Ok(true)
    }

    fn games(&self) -> Vec<Game> {
        let games = GAMES.into_iter();
        games
            .map(|(number, name)| Game {
                number,
                name: name.into(),
            })
            .collect()
    }

    fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
        let store = self.store();
        let saved = store
            .content
            .launcher("store")
            .or_else(|| store.hidden.iter().find(|l| l.id == "store"));
        let accounts = store
            .known
            .iter()
            .map(|(id, mail, _)| KnownAccount {
                id: id.clone(),
                mail: mail.clone(),
                here: saved.is_some_and(|l| l.accounts.iter().any(|a| a.login == *mail)),
            })
            .collect();
        Ok(accounts)
    }

    fn add_microsoft_account(&self, id: &str) -> Result<String> {
        let mut store = self.store();
        let Some((_, mail, picture)) = store.known.iter().find(|(k, _, _)| k == id).cloned() else {
            return Err(Problem::AccountUnknownToWindows.into());
        };
        let store_launcher = store
            .content
            .launchers
            .iter_mut()
            .find(|l| l.id == "store")
            .ok_or(Problem::LauncherNotFound)?;
        if let Some(existing) = store_launcher.accounts.iter().find(|a| a.login == mail) {
            return Ok(existing.id.clone());
        }
        let account_id = format!("m{}", store_launcher.accounts.len() + 1);
        store_launcher.accounts.push(Account {
            picture,
            ..account(&account_id, &mail, &mail)
        });
        Ok(account_id)
    }

    fn tcno_accounts(&self) -> Result<TcnoList> {
        Ok(TcnoList {
            accounts: self.store().tcno.clone(),
            unreadable: vec![],
        })
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        let turn = self.chosen.fetch_add(1, Ordering::Relaxed);
        let pixels = FILES[turn % FILES.len()].plain(264);
        let mut file = Cursor::new(vec![]);
        image::write_buffer_with_format(
            &mut file,
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .ok()?;
        Some(file.into_inner())
    }

    fn run(&self, job: &Job, talk: &Talk) -> Result<Done, Stopped> {
        if let Task::Import(chosen) = &job.task {
            return Ok(Done::Imported(self.import(chosen, talk)?));
        }
        let content = self.content();
        let launcher = content
            .launcher(&job.launcher)
            .ok_or(Problem::LauncherNotFound)?;
        if let Task::Renew(due) = &job.task {
            return Ok(self.renew(launcher, due, talk, &job.task)?);
        }
        if let Task::Update(version) = job.task {
            for (step, seconds) in [
                (update::Step::Downloading(version), 1.4),
                (update::Step::Checking, 0.6),
                (update::Step::Installing, 1.5),
            ] {
                talk.report(Report::Update(step));
                thread::sleep(self.second.mul_f64(seconds));
            }
            self.store().content.update = None;
            return Ok(Done::Updated(version));
        }
        for &step in launcher.steps(&job.task) {
            talk.step(step);
            if !matches!(step, Step::WaitingForSignIn | Step::WaitingForSignOut) {
                self.pass(step, &job.task);
            } else if !self.sign_in(launcher.kind, talk) {
                return Err(Error::Cancelled.into());
            }
        }
        match &job.task {
            Task::Switch(id, _) | Task::SignIn(id) => {
                self.set_signed_in(&launcher.id, id)?;
                self.record_switch(launcher, &job.task, id, Confirmation::Confirmed)?;
                // As with the real Steam, nothing confirms offline mode.
                let confirmation = match &job.task {
                    Task::Switch(_, Some(launcher::Wish::OfflineMode)) => {
                        Confirmation::NotConfirmed
                    }
                    _ => Confirmation::Confirmed,
                };
                Ok(Done::Switched {
                    confirmation,
                    game_started: matches!(
                        job.task,
                        Task::Switch(_, Some(launcher::Wish::Game(_)))
                    ),
                })
            }
            Task::Remove(id) => {
                let name = launcher.account(id).map(Account::shown_name);
                self.remove(&Address {
                    launcher: launcher.id.clone(),
                    account: id.clone(),
                })?;
                Ok(Done::Removed(name.unwrap_or_default().into()))
            }
            Task::Add => Ok(Done::SignedIn(self.add(&launcher.id)?)),
            _ => Ok(Done::Nothing),
        }
    }
}

/// Games of Steam, by name.
const GAMES: [(u32, &str); 24] = [
    (945_360, "Among Us"),
    (2_379_780, "Balatro"),
    (504_230, "Celeste"),
    (730, "Counter-Strike 2"),
    (268_910, "Cuphead"),
    (588_650, "Dead Cells"),
    (548_430, "Deep Rock Galactic"),
    (570, "Dota 2"),
    (427_520, "Factorio"),
    (323_190, "Frostpunk"),
    (1_145_360, "Hades"),
    (367_520, "Hollow Knight"),
    (400, "Portal"),
    (620, "Portal 2"),
    (294_100, "RimWorld"),
    (632_360, "Risk of Rain 2"),
    (252_950, "Rocket League"),
    (646_570, "Slay the Spire"),
    (413_150, "Stardew Valley"),
    (264_710, "Subnautica"),
    (440, "Team Fortress 2"),
    (105_600, "Terraria"),
    (250_900, "The Binding of Isaac: Rebirth"),
    (391_540, "Undertale"),
];

/// Every problem of the design's table.
pub fn problems() -> Vec<Problem> {
    vec![
        Problem::GameRuns,
        Problem::ProgramOpen("Fortnite".into()),
        Problem::FullScreen,
        Problem::GameNoticesKeys,
        Problem::XboxGameRuns,
        Problem::DidNotClose(vec![]),
        Problem::XboxDidNotClose(vec![]),
        Problem::RunsAsAdministrator,
        Problem::NeedsAdministrator,
        Problem::AdministratorRefused,
        Problem::NotAnAdministrator,
        Problem::LauncherNotFound,
        Problem::LoginUnusable,
        Problem::StatusNotSet,
        Problem::AccountUnknownToWindows,
        Problem::AccountListUnreadable,
        Problem::DiskFull {
            drive: "C".into(),
            needed: 2 << 30,
        },
        Problem::SwitchFailed,
        Problem::PreviousNotPutBack,
        Problem::DidNotStart,
        Problem::ServiceDidNotStart,
        Problem::Interrupted,
        Problem::AlreadySignedIn,
        Problem::OpenForOtherUser,
        Problem::BusyForOtherUser,
        Problem::SignedInUnreadable,
        Problem::TcnoNotFound,
        Problem::TcnoEncrypted,
        Problem::UpdateNotDownloaded,
        Problem::UpdateNotInstalled,
        Problem::UpdateNotGenuine,
        Problem::PictureUnusable,
        Problem::AccountListLost,
        Problem::DataFromNewerVersion,
    ]
}

/// F9 shows the next problem and Shift+F9 the one before, so that each can be looked at.
pub fn show_problems_with_f9(window: &Window) {
    let problems = problems();
    let at = std::cell::Cell::new(None);
    let desk = window.changer();
    let count = problems.len();
    window.ui().global::<State>().on_example(move |forward| {
        let next = match (at.get(), forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        };
        at.set(Some(next));
        desk(&|desk| desk.show(problems[next].clone()));
    });
}

/// The first accounts of every launcher are those of the mockup.
fn accounts(now: OffsetDateTime) -> Content {
    let mut content = mockup(now);
    let steam = &mut content.launchers[0];
    for (name, login, picture, days) in [
        ("Lioness", "lioness_7", Some(LIONESS), Some(205)),
        ("Bulldog", "sunday_bulldog", Some(BULLDOG), Some(190)),
        ("دب رمادي", "gray_bear", Some(BEAR), Some(177)),
        ("灰熊", "huixiong", None, Some(171)),
        ("🐻 Bear cub", "bear_cub", Some(BEAR), Some(160)),
        ("グリズリー", "grizzly_jp", None, Some(155)),
        (
            "The account with the longest name",
            "one_very_long_login_name_1984",
            None,
            Some(140),
        ),
        ("Гризли", "grizli", None, Some(133)),
        ("Vulture", "vulture_9", Some(VULTURE), Some(119)),
        ("Macaque", "macaque_eu", Some(MACAQUE), Some(101)),
        ("Sunday Pug", "sunday_pug", Some(PUG), Some(74)),
        ("Coyote", "coyote_x", Some(COYOTE), Some(61)),
        ("Quiet one", "quiet_one", None, None),
    ] {
        let id = format!("s{}", steam.accounts.len());
        let ends = days.map(|days| end_of(days, now));
        steam.accounts.push(Account {
            picture,
            ends,
            ..account(&id, name, login)
        });
    }
    content
}

fn mockup(now: OffsetDateTime) -> Content {
    let mail = "grizzly@example.com";
    let steam = [
        ("grizzly", "Grizzly", "grizzly_main", BEAR, 0, 198),
        ("jelly", "Jellyfish", "jelly_fish7", JELLYFISH, 1, 164),
        ("night", "Nightrun", "nightrun22", NIGHT, 21, 121),
        ("tiger", "tiger.exe", "tiger_exe", TIGER, 30, 88),
        ("garage", "Buick58", "garage_trades", CAR, 150, 40),
        ("lan", "Walrus", "lanspare", WALRUS, 180, 12),
        ("old", "Old account", "zx_2014", CAMERA, 240, -9),
    ]
    .map(|(id, name, login, picture, used, days)| Account {
        picture: Some(picture),
        ends: Some(end_of(days, now)),
        last_used: Some(now - Days::days(used)),
        ..account(id, name, login)
    });
    let others = |accounts: &[(&str, &str, &str, Picture, i64)]| {
        let one = |(id, name, login, picture, used): &(&str, &str, &str, Picture, i64)| Account {
            picture: Some(picture.clone()),
            last_used: Some(now - Days::days(*used)),
            ..account(id, name, login)
        };
        accounts.iter().map(one).collect::<Vec<_>>()
    };
    let mut launchers = vec![
        launcher(
            "steam",
            "Steam",
            Kind::Steam,
            launcher_icon("Steam"),
            steam.into(),
        ),
        launcher(
            "epic",
            "Epic Games",
            Kind::Recipe,
            launcher_icon("Epic Games"),
            others(&[
                ("e1", "Coyote", "coyote_eg", COYOTE, 0),
                ("e2", "Bulldog", "sunday_bulldog", BULLDOG, 14),
                ("e3", "Grizzly", "grizzly_main", BEAR, 30),
            ]),
        ),
        launcher(
            "riot",
            "Riot Games",
            Kind::Recipe,
            launcher_icon("Riot Games"),
            others(&[
                ("r1", "Macaque", "macaque#EUW", MACAQUE, 1),
                ("r2", "Vulture", "vulture#EUW", VULTURE, 4),
                ("r3", "Duo account", "pugduo#EUNE", BLANKET, 30),
            ]),
        ),
        launcher(
            "xbox",
            "Xbox",
            Kind::Xbox,
            launcher_icon("Xbox"),
            others(&[
                ("x1", "Grizzly", mail, BEAR, 0),
                ("x2", "Pug", "sunday.pug@example.com", PUG, 7),
            ]),
        ),
        launcher(
            "store",
            "Microsoft Store",
            Kind::Store,
            launcher_icon("Microsoft Store"),
            others(&[
                ("m1", "Grizzly", mail, BEAR, 3),
                ("m2", "home@example.com", "home@example.com", BLANKET, 3),
            ]),
        ),
    ];
    launchers[0].accounts[4].label = Some("Garage sale".into());
    launchers[0].accounts[5].label = Some("LAN spare".into());
    launchers[4].accounts[1].label = Some("Family Game Pass".into());
    let uses: [&[u64]; 5] = [
        &[41, 33, 12, 6, 3, 1, 0],
        &[11, 6, 4],
        &[14, 8, 2],
        &[5, 2],
        &[3, 3],
    ];
    let averages = [11.8, 6.4, 5.1, 8.9, 6.4];
    for ((launcher, uses), average) in launchers.iter_mut().zip(uses).zip(averages) {
        for (account, count) in launcher.accounts.iter_mut().zip(uses.iter().copied()) {
            account.uses = count;
        }
        launcher.switches = uses.iter().sum();
        launcher.switch_seconds = launcher.switches as f64 * average;
    }
    Content {
        all_launchers: all_launchers(),
        launchers,
        settings: Some(Settings {
            warn: true,
            ..Settings::default()
        }),
        update: Version::parse("1.1.0"),
        renews: true,
        stats_since: Some(Date::from_calendar_date(now.year(), Month::October, 3).unwrap()),
    }
}

fn reveal_launcher(store: &mut Store, id: &str, name: String, icon: &'static [u8]) {
    if store.content.launchers.iter().any(|l| l.id == id) {
        return;
    }
    let found = store
        .hidden
        .iter()
        .position(|l| l.id == id)
        .map(|at| store.hidden.remove(at))
        .unwrap_or_else(|| launcher(id, &name, Kind::Recipe, icon, vec![]));
    store.content.launchers.push(found);
}

/// The launchers of the page in the order of the mockup: 10 found (5 shown) and 19 not found.
fn all_launchers() -> Vec<LauncherEntry> {
    let shown = [
        ("steam", "Steam"),
        ("epic", "Epic Games"),
        ("riot", "Riot Games"),
        ("xbox", "Xbox"),
        ("store", "Microsoft Store"),
    ];
    let hidden = [
        "BattleNet",
        "EA Desktop",
        "Ubisoft",
        "Discord",
        "Spotify (Windows Store)",
    ];
    let mut entries = Vec::with_capacity(KEYS.len());
    for (id, key) in shown {
        entries.push(LauncherEntry {
            id: id.into(),
            name: shown_name(key).into(),
            icon: launcher_icon(key),
            found: true,
            shown: true,
        });
    }
    for key in hidden {
        entries.push(LauncherEntry {
            id: key.into(),
            name: shown_name(key).into(),
            icon: launcher_icon(key),
            found: true,
            shown: false,
        });
    }
    let mut missing: Vec<&str> = KEYS
        .into_iter()
        .filter(|key| !shown.iter().any(|(_, shown_key)| shown_key == key) && !hidden.contains(key))
        .filter(|key| successor(key).is_none())
        .collect();
    missing.sort_by_key(|key| shown_name(key).to_lowercase());
    for key in missing {
        entries.push(LauncherEntry {
            id: key.into(),
            name: shown_name(key).into(),
            icon: launcher_icon(key),
            found: false,
            shown: false,
        });
    }
    entries
}

fn step_seconds(step: Step, task: &Task) -> f64 {
    match (task, step) {
        (Task::Renew(_), _) => 0.75,
        (Task::Add, Step::Starting) => 0.7,
        (_, Step::Closing) => 0.95,
        (_, Step::Saving | Step::Writing) => 0.45,
        (_, Step::Starting) => 1.5,
        _ => 0.7,
    }
}

/// The end of a login with so many full days left. The hour makes sure that the last day is still
/// a full one a moment later.
fn end_of(days: i64, now: OffsetDateTime) -> OffsetDateTime {
    now + Days::days(days) + Days::HOUR
}

fn launcher(
    id: &str,
    name: &str,
    kind: Kind,
    icon: &'static [u8],
    accounts: Vec<Account>,
) -> Launcher {
    let signed_in = accounts.first().map(|account| account.id.clone());
    Launcher {
        id: id.into(),
        name: name.into(),
        kind,
        icon,
        accounts,
        signed_in,
        switches: 0,
        switch_seconds: 0.0,
    }
}

fn account(id: &str, name: &str, login: &str) -> Account {
    Account {
        id: id.into(),
        name: name.into(),
        login: login.into(),
        label: None,
        picture: None,
        own_picture: None,
        last_used: None,
        ends: None,
        uses: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_has_30_accounts() {
        let content = Demo::accounts().content();
        let accounts = content.launchers.iter().map(|l| l.accounts.len());
        assert_eq!(accounts.sum::<usize>(), 30);
    }

    #[test]
    fn unconfirmed_switches_and_stats_off_do_not_count() {
        let demo = Demo::mockup();
        let content = demo.content();
        let steam = content.launcher("steam").unwrap();
        let before = steam.switches;
        let uses_before = steam.account("jelly").unwrap().uses;
        let switch = Task::Switch("jelly".into(), None);

        demo.record_switch(steam, &switch, "jelly", Confirmation::NotConfirmed)
            .unwrap();
        demo.record_switch(steam, &switch, "jelly", Confirmation::Refused)
            .unwrap();
        demo.record_switch(
            steam,
            &Task::SignIn("jelly".into()),
            "jelly",
            Confirmation::Confirmed,
        )
        .unwrap();
        assert_eq!(demo.content().launcher("steam").unwrap().switches, before);
        assert_eq!(
            demo.content()
                .launcher("steam")
                .unwrap()
                .account("jelly")
                .unwrap()
                .uses,
            uses_before
        );

        let mut settings = content.settings.unwrap();
        settings.stats = false;
        demo.save_settings(settings).unwrap();
        demo.record_switch(steam, &switch, "jelly", Confirmation::Confirmed)
            .unwrap();
        assert_eq!(demo.content().launcher("steam").unwrap().switches, before);

        settings.stats = true;
        demo.save_settings(settings).unwrap();
        demo.record_switch(steam, &switch, "jelly", Confirmation::Confirmed)
            .unwrap();
        let after = demo.content();
        let steam = after.launcher("steam").unwrap();
        assert_eq!(steam.switches, before + 1);
        assert_eq!(steam.account("jelly").unwrap().uses, uses_before + 1);
    }

    #[test]
    fn clear_stats_also_clears_hidden_launchers() {
        let demo = Demo::mockup();
        let before = demo.content().launcher("epic").unwrap().switches;
        assert!(before > 0);
        demo.show_launcher("epic", false).unwrap();
        demo.clear_stats().unwrap();
        demo.show_launcher("epic", true).unwrap();
        let after = demo.content();
        let epic = after.launcher("epic").unwrap();
        assert_eq!(epic.switches, 0);
        assert_eq!(epic.switch_seconds, 0.0);
        assert!(epic.accounts.iter().all(|account| account.uses == 0));
    }
}
