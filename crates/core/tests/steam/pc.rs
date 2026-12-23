//! A made-up PC with Steam. Its Steam reads and writes real files the way the real one does: it
//! signs in the account that the registry names, writes its log, and saves new logins.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use raswitcher_core::accounts::{Account, Row};
use raswitcher_core::error::Error;
use raswitcher_core::jobs::{Jobs, Request, Task};
use raswitcher_core::launcher::{Launcher, Progress, Step};
use raswitcher_core::os::fake::{Fake, Running};
use raswitcher_core::os::{Clock, Folder, Folders, Registry, Value};
use raswitcher_core::steam::connect_cache::ConnectCache;
use raswitcher_core::steam::end_dates::number_of;
use raswitcher_core::steam::login_users::LoginUsers;
use raswitcher_core::steam::{Steam, root};
use raswitcher_core::switch::{Again, Done, Stopped};

pub const STEAM: &str = "Steam";
pub const GRIZZLY: &str = "76561197960265729";
pub const COYOTE: &str = "76561197960265730";
pub const JELLYFISH: &str = "76561197960265731";
/// How long Steam needs to sign an account in.
const SIGNS_IN: Duration = Duration::from_secs(8);

pub fn name_of(id: &str) -> &'static str {
    match id {
        GRIZZLY => "grizzly",
        COYOTE => "coyote",
        JELLYFISH => "jellyfish",
        _ => "somebody else",
    }
}

/// What Steam's servers and the user do in a test.
#[derive(Default)]
pub struct Plan {
    /// The accounts whose logins Steam refuses.
    pub refused: BTreeSet<&'static str>,
    /// The end date of each login, as it stands in the log.
    pub ends: BTreeMap<&'static str, &'static str>,
    /// Steam saves a new login after the next logon.
    pub renews: bool,
    /// Steam saves these logins again after the next logon: how many seconds later, and the end date
    /// that it logs from the next logon on.
    pub saves: BTreeMap<&'static str, (u64, &'static str)>,
    /// How many of the next starts end again at once.
    pub vanishes: u32,
    /// Steam does not get to a logon.
    pub offline: bool,
    /// What friends have seen at each logon: the account and the number of its status.
    pub seen: Vec<(String, String)>,
    /// The games that Steam was told to start, and who was signed in then.
    pub games: Vec<(String, String)>,
}

pub struct Shown {
    pub steps: Mutex<Vec<Step>>,
    /// The accounts that a renewal has named.
    pub accounts: Mutex<Vec<String>>,
    pub cancel: AtomicBool,
}

impl Progress for Shown {
    fn step(&self, step: Step) {
        lock(&self.steps).push(step);
    }

    fn account(&self, id: &str) {
        lock(&self.accounts).push(id.into());
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn says_signed_in(&self) -> bool {
        false
    }
}

pub struct Pc {
    pub fake: Arc<Fake>,
    pub plan: Arc<Mutex<Plan>>,
    pub jobs: Jobs,
    pub launchers: Vec<Box<dyn Launcher>>,
    pub shown: Arc<Shown>,
    /// Counts the jobs, so that a planned Cancel does not reach a later one.
    job: Arc<AtomicU32>,
    _folder: tempfile::TempDir,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn steam_folder(fake: &Fake) -> PathBuf {
    fake.folder(Folder::ProgramFilesX86).unwrap().join("Steam")
}

fn login_users(fake: &Fake) -> PathBuf {
    root::login_users(&steam_folder(fake))
}

pub fn local_vdf(fake: &Fake) -> PathBuf {
    let local = fake.folder(Folder::Local).unwrap();
    local.join("Steam").join("local.vdf")
}

pub fn app_folder(fake: &Fake) -> PathBuf {
    fake.folder(Folder::Local).unwrap().join("RASwitcher")
}

/// The file gets its time from the clock of the made-up PC.
pub fn write(fake: &Fake, path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(fake.now().into()).unwrap();
}

/// A line in one of Steam's logs, with the local time.
pub fn log(fake: &Fake, name: &str, line: &str) {
    let path = steam_folder(fake).join("logs").join(name);
    let at = fake.utc_to_local(fake.now());
    let (date, time) = (at.date(), at.time());
    let (h, m, s) = (time.hour(), time.minute(), time.second());
    let before = fs::read_to_string(&path).unwrap_or_default();
    write(
        fake,
        &path,
        &format!("{before}[{date} {h:02}:{m:02}:{s:02}] {line}\r\n"),
    );
}

fn entry_name(login: &str) -> String {
    format!("{:08x}1", crc32fast::hash(login.as_bytes()))
}

/// Steam saves a login that has not been there before.
pub fn save_login(fake: &Fake, login: &str) {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::SeqCst);
    let name = entry_name(login);
    let path = local_vdf(fake);
    let text = fs::read_to_string(&path).unwrap_or_else(|_| {
        "\"MachineUserConfigStore\"\n{\n\"Software\"\n{\n\"Valve\"\n{\n\"Steam\"\n{\n\
         \"ConnectCache\"\n{\n}\n}\n}\n}\n}\n"
            .into()
    });
    let others: Vec<_> = text.lines().filter(|line| !line.contains(&name)).collect();
    let begin = "\"ConnectCache\"\n{\n";
    let entry = format!("{begin}\"{name}\"\t\t\"0a{number:06}\"\n");
    write(
        fake,
        &path,
        &(others.join("\n") + "\n").replace(begin, &entry),
    );
}

/// A row as Steam writes it.
pub fn row(id: &str, login: &str, name: &str, remember: bool, selected: bool) -> String {
    let (remember, selected) = (u8::from(remember), u8::from(selected));
    let name = name.replace('\\', r"\\").replace('"', "\\\"");
    format!(
        "\t\"{id}\"\n\t{{\n\t\t\"AccountName\"\t\t\"{login}\"\n\t\t\"PersonaName\"\t\t\"{name}\"\n\
         \t\t\"RememberPassword\"\t\t\"{remember}\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\
         \t\t\"MostRecent\"\t\t\"{selected}\"\n\t\t\"Timestamp\"\t\t\"1790000000\"\n\t}}\n"
    )
}

pub fn users(rows: &[String]) -> String {
    format!("\"users\"\n{{\n{}}}\n", rows.concat())
}

/// The user signs in with a password. Steam logs no end date for this.
pub fn sign_in(fake: &Fake, id: &'static str, remember: bool) {
    let login = name_of(id);
    let account = Account {
        id: id.into(),
        login: login.into(),
        name: login.into(),
        ..Account::default()
    };
    let folder = steam_folder(fake);
    let list = LoginUsers::read(&folder).unwrap();
    list.select(Some(&account)).unwrap().write(&folder).unwrap();
    let mut text = fs::read_to_string(login_users(fake)).unwrap();
    if !remember {
        let row = text.find(id).unwrap();
        let mark = "\"RememberPassword\"\t\t\"";
        let mark = row + text[row..].find(mark).unwrap() + mark.len();
        text.replace_range(mark..=mark, "0");
    }
    write(fake, &login_users(fake), &text);
    save_login(fake, login);
    set_auto_login(fake, login);
    let number = number_of(id).unwrap();
    let logon = "RecvMsgClientLogOnResponse() : processing complete";
    log(
        fake,
        "connection_log.txt",
        &format!("[Logged On, 4, 1] [U:1:{number}] {logon}"),
    );
}

fn set_auto_login(fake: &Fake, login: &str) {
    let value = Value::Text(login.into());
    fake.set_value(&root::key(), "AutoLoginUser", &value)
        .unwrap();
}

pub fn auto_login(fake: &Fake) -> Option<String> {
    match fake.value(&root::key(), "AutoLoginUser").unwrap() {
        Some(Value::Text(login)) => Some(login),
        _ => None,
    }
}

/// Steam signs in by itself, if the registry names an account with a saved login.
fn signs_in_by_itself(fake: &Fake, of_steam: &Arc<Mutex<Plan>>) {
    let Some(login) = auto_login(fake) else {
        return;
    };
    let folder = steam_folder(fake);
    let list = LoginUsers::read(&folder).unwrap();
    let Some(id) = list.selected().map(|user| user.id().to_owned()) else {
        return;
    };
    assert_eq!(
        list.find(&id).unwrap().login(),
        login,
        "the registry names another account"
    );
    let logins = ConnectCache::read(&local_vdf(fake)).unwrap();
    if logins.is_some_and(|logins| logins.checksum(&login).is_none()) {
        return;
    }
    if offline(fake, &id).0 == "1" {
        return;
    }
    let mut plan = lock(of_steam);
    if plan.offline {
        return;
    }
    let number = number_of(&id).unwrap();
    let settings = fs::read_to_string(local_config(fake, &id)).unwrap_or_default();
    let status = settings.split_once(r#"ePersonaState\":"#);
    let status = status.map_or("1", |(_, rest)| &rest[..1]);
    plan.seen.push((login.clone(), status.into()));
    let ends = plan
        .ends
        .get(&*login)
        .unwrap_or(&"Mon Mar  1 18:00:03 2027");
    let jwt = format!(
        "[Connecting, 4, 0] Using JWT 1234567890, persistence: 1, steamid: [U:1:{number}], \
         issued: Sat Aug  1 18:00:03 2026, expiry: {ends}"
    );
    log(fake, "connection_log.txt", &jwt);
    let answer = if plan.refused.contains(&*login) {
        "[I:0:0] 'Access Denied'"
    } else {
        "processing complete"
    };
    let answer =
        format!("[Logged On, 4, 1] [U:1:{number}] RecvMsgClientLogOnResponse() : {answer}");
    log(fake, "connection_log.txt", &answer);
    if std::mem::take(&mut plan.renews) {
        save_login(fake, &login);
    }
    if !plan.refused.contains(&*login)
        && let Some((after, ends)) = plan.saves.remove(&*login)
    {
        let plan = of_steam.clone();
        fake.after(Duration::from_secs(after), move |fake| {
            save_login(fake, &login);
            lock(&plan).ends.insert(name_of(&id), ends);
        });
    }
}

/// Where Steam keeps the status that friends see.
pub fn local_config(fake: &Fake, id: &str) -> PathBuf {
    let number = number_of(id).unwrap().to_string();
    let folder = steam_folder(fake).join("userdata").join(number);
    folder.join("config").join("localconfig.vdf")
}

/// The two marks for the offline mode of an account in Steam's list: whether Steam starts in it, and
/// whether it does that without a question.
pub fn offline(fake: &Fake, id: &str) -> (String, String) {
    let list = LoginUsers::read(&steam_folder(fake)).unwrap();
    let user = list.find(id).unwrap();
    let mark = |name| user.text(name).to_owned();
    (mark("WantsOfflineMode"), mark("SkipOfflineModeWarning"))
}

/// The user chooses offline mode in Steam, with or without its question at each start.
pub fn goes_offline(fake: &Fake, id: &str, without_question: bool) {
    let text = fs::read_to_string(login_users(fake)).unwrap();
    let skip = u8::from(without_question);
    let row = text.find(id).unwrap();
    let marks = text[row..].replacen(
        "\"WantsOfflineMode\"\t\t\"0\"",
        &format!("\"WantsOfflineMode\"\t\t\"1\"\n\t\t\"SkipOfflineModeWarning\"\t\t\"{skip}\""),
        1,
    );
    write(fake, &login_users(fake), &(text[..row].to_owned() + &marks));
}

/// The PC as it is at this moment, with its files and their times.
pub fn copy(fake: &Fake) -> (tempfile::TempDir, Fake) {
    fn copy_files(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let from = entry.unwrap().path();
            let to = to.join(from.file_name().unwrap());
            if from.is_dir() {
                copy_files(&from, &to);
            } else {
                fs::copy(&from, &to).unwrap();
                let time = fs::metadata(&from).unwrap().modified().unwrap();
                let file = File::options().write(true).open(&to).unwrap();
                file.set_modified(time).unwrap();
            }
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let local = |fake: &Fake| fake.folder(Folder::Local).unwrap();
    let copy = fake.copy_to(folder.path());
    copy_files(&steam_folder(fake), &steam_folder(&copy));
    copy_files(&local(fake), &local(&copy));
    (folder, copy)
}

impl Pc {
    /// Grizzly is signed in, Coyote has a saved login too, Steam is open, and the app knows both.
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::new(folder.path()));
        write(&fake, &steam_folder(&fake).join("steam.exe"), "");
        let rows = [
            row(GRIZZLY, "grizzly", "Grizzly", true, true),
            row(COYOTE, "coyote", "Coy\"ote\" \\ 水母 🪼", true, false),
        ];
        write(&fake, &login_users(&fake), &users(&rows));
        set_auto_login(&fake, "grizzly");
        save_login(&fake, "coyote");
        save_login(&fake, "grizzly");
        let plan = Arc::new(Mutex::new(Plan::default()));
        let pc = Self::with(folder, fake, plan);
        pc.steam_starts();
        pc.pass(20);
        assert_eq!(pc.listed(), ["grizzly", "coyote"]);
        pc
    }

    fn with(folder: tempfile::TempDir, fake: Arc<Fake>, plan: Arc<Mutex<Plan>>) -> Self {
        let starts = Arc::new(AtomicU32::new(0));
        let of_steam = plan.clone();
        fake.on_start("steam.exe", move |fake| {
            let args = fake.started().pop().unwrap().args;
            if let Some(game) = args
                .first()
                .and_then(|a| a.strip_prefix("steam://rungameid/"))
            {
                let log = steam_folder(fake).join("logs").join("connection_log.txt");
                let log = fs::read_to_string(log).unwrap();
                let logon = log
                    .lines()
                    .rfind(|line| line.contains("processing complete"));
                let ids = [GRIZZLY, COYOTE, JELLYFISH];
                let number = |id: &&str| format!("[U:1:{}]", number_of(id).unwrap());
                let id = ids.iter().find(|id| logon.unwrap().contains(&number(id)));
                let game = (game.into(), name_of(id.unwrap()).into());
                lock(&of_steam).games.push(game);
                return Ok(());
            }
            let this = starts.fetch_add(1, Ordering::SeqCst) + 1;
            if lock(&of_steam).vanishes > 0 {
                lock(&of_steam).vanishes -= 1;
                fake.end("steam.exe");
                return Ok(());
            }
            let (starts, plan) = (starts.clone(), of_steam.clone());
            fake.after(SIGNS_IN, move |fake| {
                if starts.load(Ordering::SeqCst) == this && fake.is_running("steam.exe") {
                    signs_in_by_itself(fake, &plan);
                }
            });
            Ok(())
        });
        let app = app_folder(&fake);
        Self {
            jobs: Jobs::new(&app, fake.clone()),
            launchers: vec![Box::new(Steam::new(fake.clone(), &app, None))],
            shown: Arc::new(Shown {
                steps: Mutex::default(),
                accounts: Mutex::default(),
                cancel: AtomicBool::new(false),
            }),
            job: Arc::default(),
            plan,
            fake,
            _folder: folder,
        }
    }

    /// This PC as `copy` has kept it. The app and its Steam know nothing of what happened later.
    pub fn from_copy((folder, fake): (tempfile::TempDir, Fake)) -> Self {
        Self::with(folder, Arc::new(fake), Arc::default())
    }

    /// The same PC after the app was ended. Its Steam and its files stay.
    pub fn app_starts_again(mut self) -> Self {
        let app = app_folder(&self.fake);
        self.jobs = Jobs::new(&app, self.fake.clone());
        self.launchers = vec![Box::new(Steam::new(self.fake.clone(), &app, None))];
        self
    }

    pub fn steam_starts(&self) {
        let start = raswitcher_core::os::Start {
            program: steam_folder(&self.fake).join("steam.exe"),
            args: vec![],
            hidden: false,
        };
        raswitcher_core::os::Programs::start(&*self.fake, &start).unwrap();
    }

    pub fn steam_closes(&self) {
        self.fake.end("steam.exe");
    }

    pub fn is_open(&self) -> bool {
        self.fake.is_running("steam.exe")
    }

    pub fn starts(&self) -> usize {
        self.fake.started().len()
    }

    /// Replaces the running Steam with one that is special in some way.
    pub fn runs_instead(&self, change: impl FnOnce(&mut Running)) {
        self.steam_closes();
        let mut steam = Running::new(steam_folder(&self.fake).join("steam.exe"));
        change(&mut steam);
        self.fake.run(steam);
    }

    pub fn pass(&self, seconds: u64) {
        self.fake.pass(Duration::from_secs(seconds));
    }

    pub fn after(&self, seconds: u64, event: impl FnOnce(&Fake) + Send + 'static) {
        self.fake.after(Duration::from_secs(seconds), event);
    }

    pub fn cancel_after(&self, seconds: u64) {
        let shown = self.shown.clone();
        let (job, now) = (self.job.load(Ordering::SeqCst), self.job.clone());
        self.after(seconds, move |_| {
            if now.load(Ordering::SeqCst) == job {
                shown.cancel.store(true, Ordering::SeqCst);
            }
        });
    }

    pub fn read(&self, path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    pub fn list_file(&self) -> PathBuf {
        login_users(&self.fake)
    }

    pub fn list_text(&self) -> String {
        self.read(&self.list_file())
    }

    // What the user does in the app

    pub fn switch_to(&mut self, id: &str) -> String {
        self.run(Task::Switch {
            launcher: STEAM.into(),
            account: id.into(),
            wish: None,
        })
    }

    pub fn add(&mut self) -> String {
        self.run(Task::Add {
            launcher: STEAM.into(),
        })
    }

    pub fn remove(&mut self, id: &str) -> String {
        self.run(Task::Remove {
            launcher: STEAM.into(),
            account: id.into(),
        })
    }

    pub fn renew(&mut self, ids: &[&str]) -> String {
        self.run(renewal(ids, false))
    }

    pub fn run(&mut self, task: Task) -> String {
        self.request(&Request::new(task))
    }

    pub fn request(&mut self, request: &Request) -> String {
        lock(&self.shown.steps).clear();
        self.shown.cancel.store(false, Ordering::SeqCst);
        // Without this a mistake in the waiting would let the test run forever.
        self.cancel_after(3600);
        let result = self.jobs.run(&mut self.launchers, request, &*self.shown);
        self.job.fetch_add(1, Ordering::SeqCst);
        in_words(&result)
    }

    pub fn rows(&self) -> Vec<Row> {
        self.jobs.list(&*self.launchers[0]).unwrap()
    }

    pub fn listed(&self) -> Vec<&'static str> {
        self.rows()
            .iter()
            .map(|row| name_of(&row.account.id))
            .collect()
    }

    pub fn row(&self, id: &str) -> Account {
        let row = self.rows().into_iter().find(|row| row.account.id == id);
        row.expect("the account is listed").account
    }

    /// Who is selected everywhere, for Steam's next start.
    pub fn selected(&self) -> String {
        let list = LoginUsers::read(&steam_folder(&self.fake)).unwrap();
        let in_list = list.selected().map(|user| user.login().to_owned());
        let in_registry = auto_login(&self.fake);
        match (in_list, in_registry) {
            (None, None) => "nobody".into(),
            (Some(a), Some(b)) if a == b => a,
            other => format!("a mix: {other:?}"),
        }
    }

    pub fn has_login(&self, login: &str) -> bool {
        let logins = ConnectCache::read(&local_vdf(&self.fake)).unwrap().unwrap();
        logins.checksum(login).is_some()
    }
}

pub fn renewal(ids: &[&str], automatic: bool) -> Task {
    Task::Renew {
        accounts: ids.iter().map(|&id| id.into()).collect(),
        automatic,
    }
}

fn in_words(result: &Result<Done, Stopped>) -> String {
    match result {
        Ok(Done::Switched {
            account,
            confirmed,
            game_started,
        }) => {
            let sure = if *confirmed { "" } else { ", not confirmed" };
            let game = if *game_started { ", with a game" } else { "" };
            format!("switched to {}{sure}{game}", name_of(&account.id))
        }
        Ok(Done::SignedIn {
            account,
            was_saved,
            instead_of,
            not_remembered,
        }) => {
            let mut words = format!("signed in {}", name_of(&account.id));
            if *was_saved {
                words += ", was saved";
            }
            if let Some(asked) = instead_of {
                words += &format!(", instead of {}", name_of(&asked.id));
            }
            if *not_remembered {
                words += ", for 30 days";
            }
            words
        }
        Ok(Done::PutBack(account)) => {
            let account = account.as_ref().map_or("nobody", |a| name_of(&a.id));
            format!("put back {account}")
        }
        Ok(Done::Renewed { logins, early }) => {
            let mut words = String::new();
            for (account, outcome) in logins {
                words += &format!("{} {outcome:?}, ", name_of(&account.id));
            }
            words + &early.map_or("done".into(), |early| format!("{early:?}"))
        }
        Ok(Done::Nothing) => "nothing".into(),
        Err(stopped) => {
            let why = match &stopped.error {
                Error::Problem(problem) => problem.code().to_owned(),
                other => format!("{other:?}"),
            };
            match stopped.again {
                Again::Same => why,
                again => format!("{why}, then {again:?}"),
            }
        }
    }
}
