//! What the window shows, and what the user's actions change. It knows nothing about drawing.

use std::{
    collections::BTreeSet,
    sync::{Arc, mpsc},
    time::Instant,
};

use raswitcher_core::{
    error::{Error, Problem, Result},
    launcher::{self, Answers, Step},
};

use crate::{
    menu::{self, Menu},
    pictures::Picture,
    texts,
    ui::{MenuAction, Page},
    update,
    views::{Account, Content, Kind, Launcher, Life, Settings, Stage},
    worker::{
        Address, Backend, Done, Imported, Job, KnownAccount, NewLogin, Report, Stopped, Talk, Task,
        TcnoAccount, TcnoId, TcnoState, Wish, Worker,
    },
};

/// The longest label.
const LABEL: usize = 40;
/// The display counts the steps of a job with this many dots.
pub const DOTS: usize = 30;

pub struct Desk {
    backend: Arc<dyn Backend>,
    worker: Worker,
    pub content: Content,
    /// The ID of the open launcher.
    open: String,
    pub picked: Option<String>,
    pub query: String,
    /// What was selected before the search. It comes back if the search has found nothing.
    before_search: Option<String>,
    pub page: Page,
    pub mode: Mode,
    /// The line on the display that tells how the last job ended.
    pub note: Option<String>,
    /// The open menu of an account.
    pub menu: Option<Menu>,
    /// Where the keyboard goes next. The window takes it.
    pub focus: Option<Focus>,
    /// The user leaves the app. It ends as soon as no job is running.
    quits: bool,
    /// The app does only one job, with administrator rights, and then ends.
    only_one_job: bool,
    /// The first Clear press asks for confirmation.
    pub stats_clear_armed: bool,
    /// Microsoft accounts that Windows already knows, for the Microsoft Store page.
    pub known_accounts: Vec<KnownAccount>,
    /// Read error shown in place of the empty-list line on the Microsoft accounts page.
    pub known_error: Option<String>,
    /// Accounts found in TcNo's saved data.
    pub import_accounts: Vec<TcnoAccount>,
    /// Read error shown in place of the empty-list line on the import page.
    pub import_error: Option<String>,
    /// The launchers whose list in TcNo cannot be read.
    pub import_unreadable: Vec<String>,
    /// There is nothing to import, so the page offers to choose TcNo's folder.
    pub import_needs_folder: bool,
    pub import_selected: BTreeSet<TcnoId>,
    /// The last import could not copy these.
    pub import_failed: Vec<TcnoId>,
    /// The user has to turn the encryption off for the import, and is reminded afterwards.
    tcno_was_encrypted: bool,
    /// The daily check goes on.
    checks: bool,
    /// The second thread has a look at the logins, and an automatic renewal can be a part of that.
    looking: bool,
    /// Windows has started the check again during a look.
    check_again: bool,
    /// The daily check has just ended.
    check_over: bool,
    /// `begin` waits for the end of a look, because its renewal looks like an interrupted job.
    begins_later: bool,
    /// How often the daily task is still to be fitted. If the app ended before, nothing would start it
    /// again.
    syncs: usize,
    /// The code of the notification whose Renew button was pressed.
    link: Option<String>,
    /// Error note shown in the bottom bar of list pages (`launchers`, `known`, `import`).
    pub page_note: Option<String>,
}

/// What the display is used for.
pub enum Mode {
    Idle,
    Working(Box<Working>),
    Asking(Box<Asking>),
    Editing(Draft),
}

pub struct Working {
    pub job: Job,
    talk: Arc<Talk>,
    pub step: Option<Step>,
    /// The step of an update, which has no other ones.
    pub update: Option<update::Step>,
    /// The account that a renewal has reached.
    pub account: Option<String>,
    /// The place of the account that an import has reached.
    pub copying: Option<usize>,
    /// Dots that are lit now, and those that were lit before the last step.
    pub lit: usize,
    pub lit_before: usize,
    pub since: Instant,
    /// The account that was signed in when the job began.
    from: Option<String>,
}

/// A question or a problem.
pub enum Asking {
    Remove(String),
    Stopped(Trouble),
    /// The chosen picture cannot be used. The draft waits behind this.
    BadPicture(Draft),
}

/// The label and picture while the user edits them.
#[derive(Clone)]
pub struct Draft {
    pub account: String,
    pub label: String,
    pub own_picture: Option<Picture>,
    /// The account was added just now.
    pub fresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    /// Nothing special, but the window still gets the keys.
    Window,
    Row(String),
    Label,
    Answer,
}

/// A problem that has stopped a job.
pub struct Trouble {
    pub problem: Problem,
    /// What the right button starts, with the answer.
    pub again: Job,
    /// The name of the account from before the job.
    pub previous: Option<String>,
}

impl Working {
    /// The job waits for the user, so it can be cancelled.
    pub fn waits(&self) -> bool {
        self.waits_for_sign_in() || self.step == Some(Step::WaitingForUpdate)
    }

    pub fn waits_for_sign_in(&self) -> bool {
        use Step::{NoLoginYet, WaitingForSignIn, WaitingForSignOut};
        matches!(
            self.step,
            Some(WaitingForSignIn | WaitingForSignOut | NoLoginYet)
        )
    }

    /// The account that the display shows. Nothing for a new one.
    pub fn target(&self) -> Option<&str> {
        match &self.job.task {
            Task::Renew(_) if self.step == Some(Step::GoingBack) => self.from.as_deref(),
            Task::Renew(accounts) => self
                .account
                .as_ref()
                .or(accounts.first())
                .map(String::as_str),
            task => task.account(),
        }
    }

    /// "12.4"
    pub fn seconds(&self) -> String {
        format!("{:.1}", self.since.elapsed().as_secs_f32())
    }

    /// Nothing is on the disk yet, so the app can end at any moment.
    fn downloads(&self) -> bool {
        matches!(self.update, Some(update::Step::Downloading(_)))
    }

    fn reach(&mut self, step: Step, launcher: &Launcher) {
        self.step = Some(step);
        if step == Step::FinishingSignIn {
            // The time before was the user's.
            self.since = Instant::now();
        }
        if let Some(stage) = Stage::of(launcher, &self.job, step, self.account.as_deref()) {
            self.light(stage);
        }
    }

    fn reach_in_update(&mut self, step: update::Step) {
        let at = match step {
            update::Step::Downloading(version) => {
                // It can be newer than the one on the button.
                self.job.task = Task::Update(version);
                1
            }
            update::Step::Checking => 2,
            update::Step::Installing => 3,
        };
        self.update = Some(step);
        // The installer still has to do its part after the last step.
        self.light(Stage { at, of: 4 });
    }

    fn reach_copy(&mut self, at: usize) {
        self.copying = Some(at);
        if let Task::Import(accounts) = &self.job.task {
            let of = accounts.len().max(1);
            self.light(Stage { at: at + 1, of });
        }
    }

    fn light(&mut self, stage: Stage) {
        self.lit_before = self.lit;
        self.lit = (stage.at * DOTS + stage.of / 2) / stage.of;
    }
}

impl Desk {
    pub fn new(
        backend: Arc<dyn Backend>,
        reports: mpsc::Sender<Report>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let content = backend.content();
        let last = backend.opened_last().0;
        let last = last.and_then(|id| content.launcher(&id));
        let first = last.or(content.launchers.first());
        Self {
            worker: Worker::start(Arc::clone(&backend), reports, wake),
            open: first.map(|l| l.id.clone()).unwrap_or_default(),
            picked: first.and_then(Launcher::first_choice),
            backend,
            content,
            query: String::new(),
            before_search: None,
            page: Page::Accounts,
            mode: Mode::Idle,
            note: None,
            menu: None,
            focus: None,
            quits: false,
            only_one_job: false,
            stats_clear_armed: false,
            known_accounts: Vec::new(),
            known_error: None,
            import_accounts: Vec::new(),
            import_error: None,
            import_unreadable: Vec::new(),
            import_needs_folder: false,
            import_selected: BTreeSet::new(),
            import_failed: Vec::new(),
            tcno_was_encrypted: false,
            page_note: None,
            checks: false,
            looking: false,
            check_again: false,
            check_over: false,
            begins_later: false,
            syncs: 0,
            link: None,
        }
    }

    pub fn launcher(&self) -> Option<&Launcher> {
        self.content.launcher(&self.open)
    }

    fn account(&self, id: &str) -> Option<&Account> {
        self.launcher()?.account(id)
    }

    fn is_active(&self, id: &str) -> bool {
        self.launcher().and_then(|l| l.signed_in.as_deref()) == Some(id)
    }

    // The start and the end of the app.

    /// If an earlier job was interrupted, this puts its account back before anything else.
    pub fn begin(&mut self) {
        if self.looking {
            self.begins_later = true;
            return;
        }
        match self.backend.first_job() {
            // The end of an interrupted job is told first, and the update at the next start.
            Ok(None) if self.note.is_none() => self.note = self.backend.first_note(),
            Ok(None) => {}
            Ok(Some(job)) => self.start(job),
            Err(problem) => {
                let job = Job {
                    launcher: self.open.clone(),
                    task: Task::LeaveIt,
                    answers: Answers::default(),
                };
                self.stop(problem, job);
            }
        }
    }

    /// Does this job and nothing else. Without one, only the first question is asked.
    pub fn do_only(&mut self, job: Option<Job>) {
        self.only_one_job = true;
        match job {
            Some(job) => self.start(job),
            None => self.begin(),
        }
    }

    /// The user leaves the app. A job that waits for them counts as cancelled, and any other one
    /// goes on to its end. Only a download is not worth the wait.
    pub fn quit(&mut self) {
        self.store();
        self.wish(Wish::Cancel);
        self.leave();
    }

    /// The app ends when nothing is left to do.
    pub fn leave(&mut self) {
        self.quits = true;
        self.worker.quit(true);
    }

    /// The user has opened the window again, so the app goes on after the job.
    pub fn stay(&mut self) {
        self.quits = false;
        self.worker.quit(false);
    }

    pub fn leaves(&self) -> bool {
        self.quits
    }

    /// The user has closed the window, and the app goes on without it.
    pub fn put_away(&mut self) {
        self.store();
    }

    pub fn open_now(&self) -> &str {
        &self.open
    }

    /// Nothing is left to do, so the app can end.
    pub fn is_over(&self) -> bool {
        self.quits
            && !self.looking
            && self.syncs == 0
            && match &self.mode {
                Mode::Working(working) => working.downloads(),
                _ => true,
            }
    }

    /// The window has the focus again. Somebody may have used a launcher in the meantime.
    pub fn read_again(&self) {
        if !self.working() {
            self.worker.read_again();
        }
    }

    /// The window is open. At most once a day this asks for a newer version.
    pub fn look_for_update(&self) {
        if !self.only_one_job {
            self.worker.look_for_update();
        }
    }

    // The daily check.

    /// Windows has started the daily check.
    pub fn begin_check(&mut self) {
        self.checks = true;
        self.check_again = self.looking;
        if !self.looking {
            self.send_look(true);
        }
    }

    /// Once a minute while the check goes on.
    pub fn look_at_logins(&mut self) {
        if self.checks && !self.looking && !self.quits {
            self.send_look(false);
        }
    }

    fn send_look(&mut self, begins: bool) {
        self.looking = true;
        self.worker.check_logins(begins);
    }

    pub fn looking(&self) -> bool {
        self.looking
    }

    /// Says once that the daily check has ended.
    pub fn check_is_over(&mut self) -> bool {
        std::mem::take(&mut self.check_over)
    }

    fn looked(&mut self, goes_on: bool) {
        self.looking = false;
        if std::mem::take(&mut self.check_again) && !self.quits {
            self.send_look(true);
        } else if !goes_on {
            self.checks = false;
            self.check_over = true;
        }
    }

    /// Does what had to wait, as soon as nothing else is there.
    pub fn go_on(&mut self) {
        let has_place = |menu: &Menu| {
            self.idle() && self.page == Page::Accounts && self.account(&menu.account).is_some()
        };
        if self.menu.as_ref().is_some_and(|menu| !has_place(menu)) {
            self.menu = None;
            self.focus.get_or_insert(Focus::Window);
        }
        if self.idle() && !self.looking && !self.quits && std::mem::take(&mut self.begins_later) {
            self.begin();
        }
        self.follow_link();
    }

    /// Asks what the check could not ask. A job or a question that is there now comes first.
    pub fn begin_after_check(&mut self) {
        if self.idle() && !self.quits && !self.only_one_job {
            self.begin();
        }
    }

    /// Makes or removes the daily task, whichever fits.
    pub fn sync_daily_task(&mut self) {
        self.syncs += 1;
        self.worker.sync_daily_task();
    }

    /// Somebody pressed Renew in the notification with this code. A job or a question that is there
    /// now comes first.
    pub fn renew_by_link(&mut self, code: &str) {
        self.link = Some(code.into());
        self.store();
        self.follow_link();
    }

    /// The code works only once, so it is not taken before the renewal can begin.
    fn follow_link(&mut self) {
        let is_free = self.idle() && !self.looking && !self.begins_later && !self.quits;
        if !is_free {
            return;
        }
        let Some(code) = self.link.take() else {
            return;
        };
        if let Some(job) = self.backend.renewal_of(&code) {
            self.content = self.backend.content();
            self.start(job);
        }
    }

    pub fn show_example(&self) {
        self.backend.show_example();
    }

    fn idle(&self) -> bool {
        matches!(self.mode, Mode::Idle)
    }

    pub fn working(&self) -> bool {
        matches!(self.mode, Mode::Working(_))
    }

    pub fn asking(&self) -> bool {
        matches!(self.mode, Mode::Asking(_))
    }

    // The launchers, pages and the list.

    pub fn open_launcher(&mut self, id: &str) {
        if !self.working() && !self.needs_answer() {
            self.turn_to(id);
        }
    }

    /// A click somewhere else must not take this question away. The copy with administrator rights
    /// does nothing but its one job.
    fn needs_answer(&mut self) -> bool {
        use Problem::{AccountListLost, DataFromNewerVersion, Interrupted};
        let needs = match &self.mode {
            Mode::Asking(asking) => match &**asking {
                Asking::Stopped(trouble) => {
                    self.only_one_job
                        || matches!(
                            trouble.problem,
                            AccountListLost | DataFromNewerVersion | Interrupted
                        )
                }
                _ => false,
            },
            _ => false,
        };
        if needs {
            self.focus = Some(Focus::Answer);
        }
        needs
    }

    fn turn_to(&mut self, id: &str) {
        if self.content.launcher(id).is_none() {
            return;
        }
        self.store();
        self.mode = Mode::Idle;
        self.menu = None;
        self.open = id.into();
        self.page = Page::Accounts;
        self.query.clear();
        self.before_search = None;
        self.note = None;
        self.page_note = None;
        self.stats_clear_armed = false;
        self.picked = self.launcher().and_then(Launcher::first_choice);
        self.focus = Some(Focus::Window);
    }

    pub fn open_page(&mut self, page: Page) {
        if self.working() || self.needs_answer() {
            return;
        }
        self.store();
        self.mode = Mode::Idle;
        self.page = page;
        self.page_note = None;
        self.stats_clear_armed = false;
        self.focus = Some(Focus::Window);
    }

    pub fn clear_stats(&mut self) {
        if self.page != Page::Stats || self.content.total_switches() == 0 {
            return;
        }
        if !self.stats_clear_armed {
            self.stats_clear_armed = true;
            return;
        }
        self.stats_clear_armed = false;
        if self.backend.clear_stats().is_err() {
            self.note = Some(texts::NOT_SAVED.into());
        }
        self.content = self.backend.content();
    }

    pub fn show_launcher(&mut self, id: &str, shown: bool) {
        if self.working() {
            return;
        }
        if !shown && !self.content.can_hide_launcher() {
            return;
        }
        if self.backend.show_launcher(id, shown).is_err() {
            self.page_note = Some(texts::NOT_SAVED.into());
        } else {
            self.page_note = None;
        }
        self.content = self.backend.content();
        if !shown && self.open == id {
            self.select_first_shown_launcher();
        }
    }

    /// The user has closed the dialog for the program of a launcher.
    pub fn program_chosen(&mut self, chosen: Result<bool>) {
        match chosen {
            Ok(true) => {
                self.page_note = None;
                self.content = self.backend.content();
            }
            Ok(false) => {}
            Err(_) => self.page_note = Some(texts::NOT_SAVED.into()),
        }
    }

    fn select_first_shown_launcher(&mut self) {
        let first = self.content.launchers.first();
        self.open = first.map(|l| l.id.clone()).unwrap_or_default();
        self.query.clear();
        self.before_search = None;
        self.note = None;
        self.picked = first.and_then(Launcher::first_choice);
    }

    pub fn change_settings(&mut self, settings: Settings) {
        if self.backend.save_settings(settings).is_err() {
            self.note = Some(texts::NOT_SAVED.into());
        }
        self.content = self.backend.content();
        self.sync_daily_task();
    }

    pub fn search(&mut self, query: &str) {
        self.store();
        if !self.searching() {
            self.before_search = self.picked.clone();
        }
        self.query = query.into();
        self.page = Page::Accounts;
        self.stats_clear_armed = false;
        self.pick_visible();
        if !self.searching() {
            self.before_search = None;
        }
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn is_visible(&self, id: &str) -> bool {
        let found = self.launcher().map(|l| l.found(&self.query));
        found.is_some_and(|found| found.iter().any(|a| a.id == id))
    }

    /// Enter, F2 and the main button must never mean an account that the search hides.
    fn pick_visible(&mut self) {
        if let Some(id) = &self.picked
            && self.is_visible(id)
        {
            return;
        }
        let Some(launcher) = self.launcher() else {
            return;
        };
        let first = |query| {
            let mut found = launcher.found(query).into_iter();
            found.find(|a| !launcher.is_active(a)).map(|a| a.id.clone())
        };
        self.picked = if self.searching() {
            first(&self.query)
        } else {
            // A job may have changed the accounts during the search.
            let before = self.before_search.as_deref();
            before.and_then(|id| match launcher.account(id) {
                Some(account) if !launcher.is_active(account) => Some(id.to_owned()),
                _ => first(""),
            })
        };
    }

    /// Selects an account after a job. If the search hides it, it is there again after the search.
    fn pick_after_job(&mut self, id: Option<String>) {
        if self.searching() {
            self.before_search.clone_from(&id);
        }
        self.picked = id;
        self.pick_visible();
    }

    /// A click on the signed-in account selects nothing, because there is nothing to switch.
    pub fn pick(&mut self, id: &str) {
        if self.working() || self.asking() {
            return;
        }
        if self.store() {
            self.focus = Some(Focus::Window);
        }
        self.picked = (!self.is_active(id)).then(|| id.into());
    }

    /// Selects the next account, or the one before. The signed-in one is left out.
    pub fn pick_next(&mut self, forward: bool) {
        if !self.idle() || self.page != Page::Accounts {
            return;
        }
        let Some(launcher) = self.launcher() else {
            return;
        };
        let mut others = launcher.found(&self.query);
        others.retain(|account| !launcher.is_active(account));
        if others.is_empty() {
            return;
        }
        let last = others.len() - 1;
        let at = others
            .iter()
            .position(|a| Some(a.id.as_str()) == self.picked.as_deref());
        let next = match (at, forward) {
            (Some(at), true) if at < last => at + 1,
            (Some(at), false) if at > 0 => at - 1,
            (_, true) => 0,
            (_, false) => last,
        };
        let id = others[next].id.clone();
        self.focus = Some(Focus::Row(id.clone()));
        self.picked = Some(id);
    }

    // The menu of an account.

    pub fn open_menu(&mut self, id: &str) {
        if self.working() || self.asking() || !self.is_visible(id) {
            return;
        }
        self.pick(id);
        self.menu = Some(Menu {
            account: id.into(),
            page: menu::Page::Actions,
        });
        // The menu takes the keyboard by itself.
        self.focus = None;
    }

    pub fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            self.focus_row(menu.account);
        }
    }

    /// `game` is the number of the game, for the entry of a game.
    pub fn do_in_menu(&mut self, action: MenuAction, game: i32) {
        let Some(open) = &mut self.menu else {
            return;
        };
        match action {
            MenuAction::Games => {
                open.page = menu::Page::Reading;
                self.worker.read_games();
                return;
            }
            MenuAction::Back => {
                open.page = menu::Page::Actions;
                return;
            }
            _ => {}
        }
        let id = open.account.clone();
        self.close_menu();
        let name = self.account(&id).map(Account::shown_name);
        let name = name.unwrap_or_default();
        match action {
            MenuAction::CopyLink => self.note = Some(texts::link_copied(name)),
            MenuAction::CopyId => self.note = Some(texts::id_copied(name)),
            MenuAction::Edit => self.edit(&id),
            MenuAction::Remove if !self.is_active(&id) => self.ask(Asking::Remove(id)),
            MenuAction::Remove => {}
            _ => self.switch_with(&id, menu::wish(action, game)),
        }
    }

    // The jobs.

    /// Enter and the main button.
    pub fn switch_to_picked(&mut self) {
        if let Some(id) = self.picked.clone()
            && self.page == Page::Accounts
        {
            self.switch(&id);
        }
    }

    pub fn switch(&mut self, id: &str) {
        self.switch_with(id, None);
    }

    fn switch_with(&mut self, id: &str, wish: Option<launcher::Wish>) {
        if self.working() || self.asking() || self.is_active(id) {
            return;
        }
        self.store();
        if let Some(task) = self.task_for(id, wish) {
            self.begin_task(task);
        }
    }

    fn task_for(&self, id: &str, wish: Option<launcher::Wish>) -> Option<Task> {
        let launcher = self.launcher()?;
        let life = launcher.life(launcher.account(id)?, self.backend.clock().now());
        Some(if life == Life::Ended {
            Task::SignIn(id.into())
        } else {
            Task::Switch(id.into(), wish)
        })
    }

    pub fn add(&mut self) {
        let Some(launcher) = self.launcher().filter(|_| self.idle()) else {
            return;
        };
        if launcher.kind == Kind::Store {
            match self.backend.known_microsoft_accounts() {
                Ok(accounts) => {
                    self.known_accounts = accounts;
                    self.known_error = None;
                }
                Err(_) => {
                    self.known_accounts.clear();
                    self.known_error = Some(texts::KNOWN_NOT_READ.into());
                }
            }
            self.page_note = None;
            self.page = Page::Known;
            self.focus = Some(Focus::Window);
            return;
        }
        self.begin_task(Task::Add);
    }

    pub fn add_known_account(&mut self, id: &str) {
        if !self.idle() || self.page != Page::Known {
            return;
        }
        let mail = self
            .known_accounts
            .iter()
            .find(|account| account.id == id && !account.here)
            .map(|account| account.mail.clone());
        let Some(mail) = mail else {
            return;
        };
        match self.backend.add_microsoft_account(id) {
            Ok(account_id) => {
                self.page_note = None;
                self.content = self.backend.content();
                self.page = Page::Accounts;
                self.picked = Some(account_id);
                self.note = Some(texts::added_known(&mail));
                self.focus = Some(Focus::Window);
            }
            Err(_) => self.page_note = Some(texts::NOT_SAVED.into()),
        }
    }

    pub fn sign_in_another(&mut self) {
        if self.idle() && self.launcher().is_some() {
            self.page_note = None;
            self.begin_task(Task::Add);
        }
    }

    pub fn open_import(&mut self) {
        if self.working() {
            return;
        }
        self.store();
        self.mode = Mode::Idle;
        self.page_note = None;
        self.stats_clear_armed = false;
        self.import_failed.clear();
        match self.backend.tcno_accounts() {
            Ok(list) => {
                let ready = list
                    .accounts
                    .iter()
                    .filter(|a| a.state == TcnoState::Ready)
                    .map(|a| (a.launcher.clone(), a.id.clone()));
                self.import_selected = ready.collect();
                self.import_needs_folder = list.accounts.is_empty() && list.unreadable.is_empty();
                self.import_accounts = list.accounts;
                self.import_unreadable = list.unreadable;
                self.import_error = None;
            }
            Err(error) => self.show_import_error(&error),
        }
        self.page = Page::Import;
        self.focus = Some(Focus::Window);
    }

    /// Nothing can be imported before the user has done something about this.
    fn show_import_error(&mut self, error: &Error) {
        let is = |problem| matches!(error, Error::Problem(p) if *p == problem);
        self.tcno_was_encrypted |= is(Problem::TcnoEncrypted);
        self.import_needs_folder = is(Problem::TcnoNotFound);
        self.import_accounts.clear();
        self.import_unreadable.clear();
        self.import_selected.clear();
        self.import_error = Some(texts::tcno_problem(error));
    }

    /// The user has closed the dialog for TcNo's folder.
    pub fn tcno_folder_chosen(&mut self, chosen: Result<bool>) {
        if self.working() || self.page != Page::Import {
            return;
        }
        match chosen {
            Ok(true) => self.open_import(),
            Ok(false) => {}
            Err(error) => self.show_import_error(&error),
        }
    }

    pub fn toggle_import(&mut self, launcher: &str, id: &str) {
        if !self.idle() || self.page != Page::Import {
            return;
        }
        let wanted = (launcher.to_owned(), id.to_owned());
        let mut accounts = self.import_accounts.iter();
        if !accounts.any(|a| a.is(&wanted) && a.state == TcnoState::Ready) {
            return;
        }
        if !self.import_selected.remove(&wanted) {
            self.import_selected.insert(wanted);
        }
    }

    /// In the order of the page.
    fn chosen_imports(&self) -> Vec<TcnoId> {
        let ready = self.import_accounts.iter();
        let ready = ready.filter(|a| a.state == TcnoState::Ready);
        ready
            .map(|a| (a.launcher.clone(), a.id.clone()))
            .filter(|id| self.import_selected.contains(id))
            .collect()
    }

    pub fn import_selected_count(&self) -> usize {
        self.chosen_imports().len()
    }

    pub fn run_import(&mut self) {
        if !self.idle() || self.page != Page::Import {
            return;
        }
        let chosen = self.chosen_imports();
        if !chosen.is_empty() {
            self.page_note = None;
            self.begin_task(Task::Import(chosen));
        }
    }

    /// If an account is missing, the page of the import comes back and shows which one.
    fn end_import(&mut self, chosen: &[TcnoId], ended: Result<Imported, Stopped>) {
        let imported = match ended {
            Ok(imported) => imported,
            Err(stopped) => return self.stop_import(stopped),
        };
        let failed = imported.failed;
        for account in &mut self.import_accounts {
            if chosen.iter().any(|id| account.is(id)) && !failed.iter().any(|id| account.is(id)) {
                account.state = TcnoState::AlreadyHere;
            }
        }
        let copied = chosen.len() - failed.len() - imported.already_here.len();
        let remind = |text: String| match self.tcno_was_encrypted {
            true => format!("{text} {}", texts::ENCRYPT_AGAIN),
            false => text,
        };
        if copied == 0 || !failed.is_empty() {
            let text = texts::partly_imported(copied, failed.len());
            self.page_note = (!failed.is_empty()).then(|| remind(text));
            self.import_failed = failed;
            self.page = Page::Import;
            return;
        }
        let note = remind(texts::imported(copied));
        self.tcno_was_encrypted = false;
        if let Some(launcher) = imported.launcher {
            self.turn_to(&launcher);
        }
        self.note = Some(note);
    }

    fn stop_import(&mut self, stopped: Stopped) {
        use Problem::{BusyForOtherUser, DataFromNewerVersion, TcnoEncrypted, TcnoNotFound};
        self.page = Page::Import;
        match stopped.error {
            Error::Problem(TcnoEncrypted | TcnoNotFound) => self.show_import_error(&stopped.error),
            Error::Problem(problem @ (BusyForOtherUser | DataFromNewerVersion)) => {
                let again = Job {
                    launcher: self.open.clone(),
                    task: Task::Import(self.chosen_imports()),
                    answers: Answers::default(),
                };
                self.stop(problem, again);
            }
            // The texts of the other problems speak of a switch. After a crash, some of the accounts
            // can be here, so the page reads the list again.
            _ => {
                self.open_import();
                self.page_note = Some(texts::NOT_ALL_COPIED.into());
            }
        }
    }

    pub fn renew(&mut self) {
        let can = self.idle() && self.content.renews;
        let Some(launcher) = self.launcher().filter(|_| can) else {
            return;
        };
        let due = launcher.renewable(self.backend.clock().now());
        let due: Vec<_> = due.into_iter().map(|a| a.id.clone()).collect();
        if !due.is_empty() {
            self.begin_task(Task::Renew(due));
        }
    }

    pub fn update(&mut self) {
        if self.working() || self.needs_answer() {
            return;
        }
        if let Some(version) = self.content.update {
            self.store();
            self.begin_task(Task::Update(version));
        }
    }

    /// Every task begins without answers.
    fn begin_task(&mut self, task: Task) {
        self.start(Job {
            launcher: self.open.clone(),
            task,
            answers: Answers::default(),
        });
    }

    fn start(&mut self, job: Job) {
        // The job of an interrupted switch can belong to another launcher.
        if job.launcher != self.open {
            self.turn_to(&job.launcher);
        }
        self.page = Page::Accounts;
        self.note = None;
        self.focus = Some(Focus::Window);
        self.mode = Mode::Working(Box::new(Working {
            talk: self.worker.send(job.clone()),
            job,
            step: None,
            update: None,
            account: None,
            copying: None,
            lit: 0,
            lit_before: 0,
            since: Instant::now(),
            from: self.launcher().and_then(|l| l.signed_in.clone()),
        }));
    }

    pub fn wish(&mut self, wish: Wish) {
        if let Mode::Working(working) = &self.mode {
            working.talk.wish(wish);
        }
    }

    pub fn report(&mut self, report: Report) {
        self.content = self.backend.content();
        if matches!(report, Report::Picture) {
            return;
        }
        match report {
            Report::Checked(goes_on) => self.looked(goes_on),
            Report::TaskFits => self.syncs -= 1,
            Report::Games(games) => {
                if let Some(menu) = &mut self.menu
                    && matches!(menu.page, menu::Page::Reading)
                {
                    menu.page = menu::Page::Games(games);
                }
            }
            _ => self.take_report(report),
        }
        self.go_on();
    }

    fn take_report(&mut self, report: Report) {
        if let (Report::Read, false) = (&report, self.working()) {
            self.after_reading();
            return;
        }
        let Mode::Working(working) = &mut self.mode else {
            return;
        };
        match report {
            Report::Read
            | Report::Picture
            | Report::Games(_)
            | Report::Checked(_)
            | Report::TaskFits => {}
            Report::Account(id) => working.account = Some(id),
            Report::Update(step) => working.reach_in_update(step),
            Report::Copying(at) => working.reach_copy(at),
            Report::Step(step) => {
                let waited = working.waits();
                if let Some(launcher) = self.content.launcher(&self.open) {
                    working.reach(step, launcher);
                }
                if waited && !working.waits() {
                    self.focus = Some(Focus::Window);
                }
            }
            Report::Ended(ended) => {
                if let Mode::Working(working) = std::mem::replace(&mut self.mode, Mode::Idle) {
                    self.focus = Some(Focus::Window);
                    let was_first = matches!(working.job.task, Task::PutBack(_) | Task::LeaveIt);
                    self.end(*working, ended);
                    if was_first && self.idle() && !self.quits && !self.only_one_job {
                        self.begin();
                    }
                    self.quits |= self.only_one_job && !self.asking();
                }
            }
        }
    }

    /// Somebody may have signed in to the selected account, or removed it.
    fn after_reading(&mut self) {
        if self.content.launcher(&self.open).is_none()
            && let Some(first) = self.content.launchers.first()
        {
            self.open.clone_from(&first.id);
        }
        let picked = self.picked.as_deref();
        if picked.is_none_or(|id| self.account(id).is_none() || self.is_active(id)) {
            self.pick_after_job(self.launcher().and_then(Launcher::first_choice));
        }
    }

    fn end(&mut self, working: Working, ended: Result<Done, Stopped>) {
        if let Task::Import(chosen) = &working.job.task {
            let ended = ended.map(|done| match done {
                Done::Imported(imported) => imported,
                _ => Imported::default(),
            });
            return self.end_import(chosen, ended);
        }
        let Some(launcher) = self.launcher() else {
            return;
        };
        let name = |id: &str| launcher.account(id).map(Account::shown_name);
        match ended {
            Ok(Done::Switched {
                confirmation,
                game_started,
            }) => {
                let seconds = working.seconds();
                let text = match working.job.task {
                    Task::Switch(_, Some(launcher::Wish::OfflineMode)) => {
                        texts::in_offline_mode(&launcher.name)
                    }
                    Task::Switch(_, Some(launcher::Wish::Game(_))) => {
                        texts::with_game(launcher, confirmation, game_started, &seconds)
                    }
                    _ => texts::switched(launcher, confirmation, &seconds),
                };
                self.note = Some(text);
                // Going back to the last account is the most likely next step.
                self.pick_after_job(working.from);
            }
            Ok(Done::SignedIn(login)) => {
                self.end_sign_in(login, working.from);
                // Steam has refused the login, and the user has signed in again.
                if let Task::Switch(_, Some(launcher::Wish::Game(_))) = working.job.task {
                    let note = self.note.take();
                    self.note = Some(texts::without_game(note));
                }
            }
            Ok(Done::Renewed {
                until,
                renewed,
                not_needed,
                failed,
                refused,
                early,
            }) => {
                let not_needed: Vec<_> = not_needed.iter().filter_map(|id| name(id)).collect();
                let failed: Vec<_> = failed.iter().filter_map(|id| name(id)).collect();
                let refused: Vec<_> = refused.iter().filter_map(|id| name(id)).collect();
                let until = self.backend.clock().utc_to_local(until).date();
                self.note = Some(texts::renewed(
                    &launcher.name,
                    renewed.len(),
                    &not_needed,
                    until,
                    &failed,
                    &refused,
                    early,
                ));
            }
            Ok(Done::Removed(name)) => {
                let next = launcher.first_choice();
                self.note = Some(texts::removed(&name));
                self.pick_after_job(next);
            }
            Ok(Done::PutBack(previous)) => {
                let next = launcher.first_choice();
                self.note = Some(texts::put_back(previous.as_deref().and_then(name)));
                self.pick_after_job(next);
            }
            Ok(Done::Nothing | Done::Imported(_)) => self.pick_after_job(launcher.first_choice()),
            Ok(Done::HandedOver) => self.quits = true,
            #[cfg(feature = "demo")]
            Ok(Done::Updated(version)) => self.note = Some(texts::updated(version)),
            Err(Stopped {
                error: Error::Cancelled,
                previous,
                ..
            }) => {
                let active = working.from.as_deref().and_then(name);
                let active = previous.as_deref().or(active);
                self.note = Some(texts::cancelled(&working.job.task, active));
            }
            Err(Stopped { error, .. })
                if matches!(working.job.task, Task::Remove(_))
                    && !matches!(error, Error::Problem(_)) =>
            {
                self.note = Some(texts::NOT_SAVED.into());
            }
            Err(stopped) => {
                let problem = match stopped.error {
                    Error::Problem(problem) => problem,
                    // The log has the details.
                    _ => Problem::SwitchFailed,
                };
                let again = stopped.again.map_or(working.job, |job| *job);
                // The question can be about an earlier job of another launcher.
                if again.launcher != self.open {
                    self.turn_to(&again.launcher);
                }
                self.ask(Asking::Stopped(Trouble {
                    problem,
                    again,
                    previous: stopped.previous,
                }));
            }
        }
    }

    fn end_sign_in(&mut self, login: NewLogin, from: Option<String>) {
        let Some(launcher) = self.launcher() else {
            return;
        };
        let name = |id: &str| launcher.account(id).map(Account::shown_name);
        let wanted = login.instead_of.as_deref().and_then(name);
        let text = name(&login.account)
            .map(|name| texts::signed_in(&launcher.name, &login, name, wanted))
            .filter(|text| !text.is_empty());
        self.note = text;
        self.pick_after_job(from.filter(|from| *from != login.account));
        if login.is_new && !self.only_one_job {
            self.open_draft(&login.account, true);
        }
    }

    // Questions and problems.

    fn ask(&mut self, asking: Asking) {
        self.mode = Mode::Asking(Box::new(asking));
        self.focus = Some(Focus::Answer);
    }

    /// Shows a problem in place of this job.
    fn stop(&mut self, problem: Problem, again: Job) {
        self.ask(Asking::Stopped(Trouble {
            problem,
            again,
            previous: None,
        }));
    }

    /// The launcher whose program the user has to choose before the job can go on.
    pub fn misses_program(&self) -> Option<&str> {
        match &self.mode {
            Mode::Asking(asking) => match &**asking {
                Asking::Stopped(trouble) if trouble.problem == Problem::LauncherNotFound => {
                    Some(&trouble.again.launcher)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The left button, or the only one. It changes nothing.
    pub fn no(&mut self) {
        let Mode::Asking(asking) = std::mem::replace(&mut self.mode, Mode::Idle) else {
            return;
        };
        self.focus = Some(Focus::Window);
        match *asking {
            Asking::BadPicture(draft) => {
                self.mode = Mode::Editing(draft);
                self.focus = Some(Focus::Label);
            }
            Asking::Stopped(trouble) => match trouble.problem {
                Problem::DataFromNewerVersion => self.quits = true,
                // The note of the job has to go, or the app would ask at every start.
                Problem::Interrupted => {
                    self.start(Job {
                        task: Task::LeaveIt,
                        ..trouble.again
                    });
                }
                _ => {}
            },
            Asking::Remove(_) => {}
        }
        self.quits |= self.only_one_job && !self.working();
        self.go_on();
    }

    pub fn yes(&mut self) {
        let Mode::Asking(asking) = std::mem::replace(&mut self.mode, Mode::Idle) else {
            return;
        };
        self.focus = Some(Focus::Window);
        match *asking {
            Asking::Remove(id) => self.begin_task(Task::Remove(id)),
            Asking::BadPicture(_) => {}
            Asking::Stopped(Trouble {
                problem,
                again: mut job,
                ..
            }) => {
                let signs_in = matches!(
                    problem,
                    Problem::LoginUnusable | Problem::AccountUnknownToWindows
                );
                if let (true, Task::Switch(id, _)) = (signs_in, &job.task) {
                    job.task = Task::SignIn(id.clone());
                }
                job.answers.agree(problem);
                self.start(job);
            }
        }
    }

    // Label, picture and removal.

    /// Opens the editor for the given account, or for the selected one, or for the signed-in one.
    pub fn edit(&mut self, id: &str) {
        if self.working() || self.asking() || self.page != Page::Accounts {
            return;
        }
        self.store();
        let signed_in = self.launcher().and_then(|l| l.signed_in.clone());
        let signed_in = signed_in.filter(|id| self.is_visible(id));
        let given = (!id.is_empty()).then(|| id.to_owned());
        if let Some(id) = given.or_else(|| self.picked.clone()).or(signed_in) {
            if !self.is_active(&id) {
                self.picked = Some(id.clone());
            }
            self.open_draft(&id, false);
        }
    }

    fn open_draft(&mut self, id: &str, fresh: bool) {
        let Some(account) = self.account(id) else {
            return;
        };
        self.mode = Mode::Editing(Draft {
            account: id.into(),
            label: account.shown_name().into(),
            own_picture: account.own_picture.clone(),
            fresh,
        });
        self.focus = Some(Focus::Label);
    }

    pub fn type_label(&mut self, label: &str) {
        if let Mode::Editing(draft) = &mut self.mode {
            draft.label = label.chars().take(LABEL).collect();
        }
    }

    pub fn use_picture(&mut self, file: &[u8]) {
        let Mode::Editing(draft) = &mut self.mode else {
            return;
        };
        match Picture::from_file(file) {
            Ok(picture) => draft.own_picture = Some(picture),
            Err(_) => {
                let draft = draft.clone();
                self.ask(Asking::BadPicture(draft));
            }
        }
    }

    pub fn use_launchers_picture(&mut self) {
        if let Mode::Editing(draft) = &mut self.mode {
            draft.own_picture = None;
            self.focus = Some(Focus::Label);
        }
    }

    pub fn save(&mut self) {
        if let Mode::Editing(draft) = &self.mode {
            let id = draft.account.clone();
            self.store();
            self.focus_row(id);
        }
    }

    pub fn cancel_edit(&mut self) {
        if let Mode::Editing(draft) = &self.mode {
            let id = draft.account.clone();
            self.mode = Mode::Idle;
            self.focus_row(id);
        }
    }

    /// A row that the search hides cannot take the keyboard.
    fn focus_row(&mut self, id: String) {
        self.focus = Some(if self.is_visible(&id) {
            Focus::Row(id)
        } else {
            Focus::Window
        });
    }

    /// Keeps what was typed, the way renaming a file does. Says whether there was something to keep.
    fn store(&mut self) -> bool {
        let Mode::Editing(draft) = &self.mode else {
            return false;
        };
        let draft = draft.clone();
        self.mode = Mode::Idle;
        let Some(account) = self.account(&draft.account) else {
            return false;
        };
        let label = draft.label.trim();
        let label = (!label.is_empty() && label != account.name).then(|| label.to_owned());
        let address = self.address(&draft.account);
        let saved = self.backend.relabel(&address, label, draft.own_picture);
        self.content = self.backend.content();
        if saved.is_err() {
            self.note = Some(texts::NOT_SAVED.into());
        }
        // With the new label the search may no longer find it.
        self.pick_visible();
        true
    }

    /// Asks before the account in the editor is removed.
    pub fn ask_to_remove(&mut self) {
        if let Mode::Editing(draft) = &self.mode {
            let id = draft.account.clone();
            if !self.is_active(&id) {
                self.ask(Asking::Remove(id));
            }
        }
    }

    fn address(&self, account: &str) -> Address {
        Address {
            launcher: self.open.clone(),
            account: account.into(),
        }
    }

    /// Shows a problem as if it had stopped a switch to the selected account.
    #[cfg(feature = "demo")]
    pub fn show(&mut self, problem: Problem) {
        if self.working() {
            return;
        }
        self.mode = Mode::Idle;
        let target = self.picked.clone().and_then(|id| self.task_for(&id, None));
        let job = Job {
            launcher: self.open.clone(),
            task: target.unwrap_or(Task::Add),
            answers: Answers::default(),
        };
        self.page = Page::Accounts;
        self.stop(problem, job);
    }
}

#[cfg(all(test, feature = "demo"))]
mod tests {
    use std::time::Duration;

    use raswitcher_core::launcher::Confirmation;

    use super::*;
    use crate::demo::Demo;

    struct Test {
        desk: Desk,
        reports: mpsc::Receiver<Report>,
    }

    /// The accounts of the mockup and jobs that take no time.
    fn quick() -> Test {
        with(Demo::mockup().with_second(Duration::ZERO))
    }

    fn with(backend: impl Backend + 'static) -> Test {
        let (sender, reports) = mpsc::channel();
        let desk = Desk::new(Arc::new(backend), sender, || {});
        Test { desk, reports }
    }

    impl Test {
        /// Takes reports until the job has reached this point.
        fn until(&mut self, reached: impl Fn(&Desk) -> bool) {
            while !reached(&self.desk) {
                let report = self.reports.recv_timeout(Duration::from_secs(10));
                self.desk.report(report.expect("the job goes on"));
            }
        }

        fn finish(&mut self) {
            self.until(|desk| !desk.working());
        }

        fn note(&self) -> &str {
            self.desk.note.as_deref().unwrap_or_default()
        }

        fn signed_in(&self) -> &str {
            let launcher = self.desk.launcher().unwrap();
            launcher.signed_in.as_deref().unwrap_or_default()
        }

        fn draft(&self) -> &Draft {
            match &self.desk.mode {
                Mode::Editing(draft) => draft,
                _ => panic!("the editor is closed"),
            }
        }

        fn name(&self, id: &str) -> &str {
            self.desk.account(id).unwrap().shown_name()
        }

        fn waits(&self) -> bool {
            matches!(&self.desk.mode, Mode::Working(working) if working.waits())
        }
    }

    #[test]
    fn a_switch_selects_the_account_it_came_from() {
        let mut test = quick();
        test.desk.pick("night");
        test.desk.switch_to_picked();
        assert_eq!(test.signed_in(), "grizzly");
        test.finish();
        assert_eq!(test.signed_in(), "night");
        assert_eq!(test.desk.picked.as_deref(), Some("grizzly"));
        assert!(test.note().starts_with("Signed in to Steam in 0."));
    }

    #[test]
    fn every_kind_of_launcher_can_switch_and_add() {
        for launcher in ["steam", "epic", "riot", "xbox", "store"] {
            let mut test = quick();
            test.desk.open_launcher(launcher);
            let before = test.signed_in().to_owned();
            test.desk.switch_to_picked();
            test.finish();
            assert_ne!(test.signed_in(), before, "{launcher}");

            test.desk.add();
            if launcher == "store" {
                assert_eq!(test.desk.page, Page::Known);
                test.desk.sign_in_another();
            }
            test.until(Desk::waits_or_done);
            test.desk.wish(Wish::SignedIn);
            test.finish();
            assert!(test.draft().fresh, "{launcher}");
            assert_eq!(test.signed_in(), test.draft().account);
        }
    }

    #[test]
    fn cancel_ends_a_sign_in_and_changes_nothing() {
        let slow = Duration::from_millis(100);
        let mut test = with(Demo::mockup().with_second(slow));
        test.desk.pick("old");
        test.desk.switch_to_picked();
        test.until(Desk::waits_or_done);
        assert!(test.waits());
        test.desk.wish(Wish::Cancel);
        test.finish();
        assert_eq!(test.signed_in(), "grizzly");
        assert_eq!(
            test.note(),
            "Cancelled. You are signed in as Grizzly again."
        );

        test.desk.add();
        test.until(Desk::waits_or_done);
        test.desk.wish(Wish::Cancel);
        test.finish();
        assert_eq!(test.note(), "No account was added.");
    }

    #[test]
    fn a_sign_in_that_is_not_done_yet_goes_on() {
        let mut test = with(Demo::mockup().with_second(Duration::from_millis(100)));
        test.desk.open_launcher("epic");
        test.desk.add();
        test.until(Desk::waits_or_done);
        test.desk.wish(Wish::SignedIn);
        let told = |desk: &Desk| matches!(&desk.mode, Mode::Working(w) if w.step == Some(Step::NoLoginYet));
        test.until(told);
        assert!(test.waits());
        test.desk.wish(Wish::Cancel);
        test.finish();
    }

    #[test]
    fn renew_gives_every_due_login_a_new_date() {
        let mut test = quick();
        test.desk.renew();
        test.finish();
        assert!(
            test.note()
                .starts_with("2 logins renewed. They last until ")
        );
        let launcher = test.desk.launcher().unwrap();
        assert!(
            launcher
                .renewable(test.desk.backend.clock().now())
                .is_empty()
        );
        assert_eq!(test.signed_in(), "grizzly");
    }

    #[test]
    fn nothing_else_begins_during_a_job() {
        let mut test = with(Demo::mockup().with_second(Duration::from_millis(100)));
        test.desk.switch_to_picked();
        test.desk.open_launcher("epic");
        test.desk.open_page(Page::Stats);
        test.desk.pick("night");
        test.desk.pick_next(true);
        test.desk.edit("night");
        test.desk.renew();
        test.desk.add();
        assert_eq!(test.desk.open, "steam");
        assert_eq!(test.desk.picked.as_deref(), Some("jelly"));
        test.finish();
        assert_eq!(test.signed_in(), "jelly");
        assert_eq!(test.desk.page, Page::Accounts);
    }

    #[test]
    fn yes_sends_the_same_job_again_with_the_answer() {
        let mut test = quick();
        test.desk.show(Problem::GameRuns);
        test.desk.yes();
        let Mode::Working(working) = &test.desk.mode else {
            panic!("no job")
        };
        assert_eq!(working.job.task, Task::Switch("jelly".into(), None));
        assert!(working.job.answers.ask(Problem::GameRuns).is_ok());
        test.finish();

        test.desk.show(Problem::LoginUnusable);
        test.desk.yes();
        let Mode::Working(working) = &test.desk.mode else {
            panic!("no job")
        };
        assert_eq!(working.job.task, Task::SignIn("grizzly".into()));
    }

    #[test]
    fn no_leaves_everything_as_it_is() {
        for problem in crate::demo::problems() {
            let mut test = quick();
            let before = test.desk.content.clone();
            let quits = problem == Problem::DataFromNewerVersion;
            test.desk.show(problem);
            test.desk.no();
            // Only the note of an interrupted job goes, and that is a job as well.
            test.finish();
            assert!(test.desk.idle());
            assert!(test.desk.content == before);
            assert_eq!(test.desk.quits, quits);
        }
    }

    #[test]
    fn a_click_somewhere_else_does_not_answer_an_important_question() {
        let stays = |problem: Problem, only_one_job| {
            let mut test = quick();
            test.desk.only_one_job = only_one_job;
            test.desk.show(problem);
            test.desk.open_launcher("epic");
            test.desk.open_page(Page::Settings);
            test.desk.asking() && test.desk.open == "steam" && test.desk.page == Page::Accounts
        };
        assert!(stays(Problem::Interrupted, false));
        assert!(stays(Problem::DataFromNewerVersion, false));
        assert!(stays(Problem::AccountListLost, false));
        assert!(!stays(Problem::GameRuns, false));
        // The copy with administrator rights does nothing else.
        assert!(stays(Problem::GameRuns, true));
    }

    #[test]
    fn a_question_about_another_launcher_shows_that_launcher() {
        let mut test = quick();
        test.desk.switch_to_picked();
        let put_back = Job {
            launcher: "epic".into(),
            task: Task::PutBack(None),
            answers: Answers::default(),
        };
        test.desk.report(Report::Ended(Err(Stopped {
            error: Problem::Interrupted.into(),
            previous: None,
            again: Some(put_back.into()),
        })));
        assert!(test.desk.asking());
        assert_eq!(test.desk.open, "epic");
    }

    #[test]
    fn the_arrows_leave_out_the_signed_in_account_and_go_around() {
        let mut test = quick();
        test.desk.open_launcher("epic");
        let mut picked = vec![];
        for forward in [true, true, false, false] {
            test.desk.pick_next(forward);
            picked.push(test.desk.picked.clone().unwrap());
        }
        assert_eq!(picked, ["e3", "e2", "e3", "e2"]);
        test.desk.search("grizzly");
        test.desk.pick_next(true);
        assert_eq!(test.desk.picked.as_deref(), Some("e3"));
    }

    #[test]
    fn a_search_that_hides_the_selected_account_selects_its_first_match() {
        let mut test = quick();
        let picked = |test: &mut Test, query| {
            test.desk.search(query);
            test.desk.picked.clone().unwrap_or_default()
        };
        assert_eq!(test.desk.picked.as_deref(), Some("jelly"));
        // Jellyfish fits as well, so it stays.
        assert_eq!(picked(&mut test, "l"), "jelly");
        assert_eq!(picked(&mut test, "la"), "lan");
        assert_eq!(picked(&mut test, "l"), "lan");
        assert_eq!(picked(&mut test, ""), "lan");
        // Nothing fits, so the account from before the search comes back.
        assert_eq!(picked(&mut test, "t"), "night");
        assert_eq!(picked(&mut test, "tzz"), "");
        assert_eq!(picked(&mut test, ""), "lan");
        // Nobody can switch to the signed-in account.
        assert_eq!(picked(&mut test, "grizzly"), "");
        assert_eq!(picked(&mut test, " "), "lan");
    }

    #[test]
    fn without_a_match_no_key_means_a_hidden_account() {
        let mut test = quick();
        test.desk.search("zzz");
        test.desk.switch_to_picked();
        test.desk.pick_next(true);
        test.desk.edit("");
        assert!(test.desk.idle());
        assert_eq!(test.desk.picked, None);
        // The signed-in account can still be edited when it is there to see.
        test.desk.search("grizzly");
        test.desk.edit("");
        assert_eq!(test.draft().account, "grizzly");
    }

    #[test]
    fn nothing_hidden_is_selected_after_a_job_or_an_edit_during_a_search() {
        let mut test = quick();
        test.desk.search("tiger");
        test.desk.switch_to_picked();
        test.finish();
        assert_eq!(test.signed_in(), "tiger");
        assert_eq!(test.desk.picked, None);
        test.desk.search("");
        assert_eq!(test.desk.picked.as_deref(), Some("grizzly"));

        test.desk.search("lan");
        test.desk.edit("");
        test.desk.type_label("Spare");
        test.desk.search("walrus");
        assert_eq!(test.desk.picked.as_deref(), Some("lan"));
        test.desk.search("spare");
        test.desk.edit("");
        test.desk.type_label("Second PC");
        test.desk.save();
        // Its login name is still "lanspare".
        assert_eq!(test.desk.focus, Some(Focus::Row("lan".into())));

        test.desk.search("second");
        test.desk.edit("");
        test.desk.type_label("Third PC");
        test.desk.save();
        assert_eq!(test.desk.picked, None);
        assert_eq!(test.desk.focus, Some(Focus::Window));

        test.desk.search("garage");
        test.desk.edit("");
        test.desk.ask_to_remove();
        test.desk.yes();
        test.finish();
        assert_eq!(test.desk.picked, None);
    }

    #[test]
    fn what_was_typed_stays_after_a_click_elsewhere() {
        let mut test = quick();
        test.desk.edit("night");
        test.desk.type_label("  Moon ");
        test.desk.pick("tiger");
        assert_eq!(test.name("night"), "Moon");
        assert_eq!(test.desk.picked.as_deref(), Some("tiger"));

        test.desk.edit("night");
        test.desk.type_label("Sun");
        test.desk.cancel_edit();
        assert_eq!(test.name("night"), "Moon");
        assert_eq!(test.desk.focus, Some(Focus::Row("night".into())));
    }

    #[test]
    fn an_empty_label_brings_back_the_launchers_name() {
        for label in ["", "  ", "Buick58"] {
            let mut test = quick();
            test.desk.edit("garage");
            test.desk.type_label(label);
            test.desk.save();
            assert_eq!(test.desk.account("garage").unwrap().label, None);
        }
        let mut test = quick();
        test.desk.edit("garage");
        test.desk.type_label(&"é".repeat(60));
        assert_eq!(test.draft().label.chars().count(), LABEL);
    }

    #[test]
    fn a_bad_picture_does_not_lose_the_label() {
        let mut test = quick();
        test.desk.edit("night");
        test.desk.type_label("Moon");
        test.desk.use_picture(b"no picture");
        assert!(test.desk.asking());
        test.desk.no();
        assert_eq!(test.draft().label, "Moon");

        let file = test.desk.backend.choose_picture().unwrap();
        test.desk.use_picture(&file);
        test.desk.save();
        assert!(test.desk.account("night").unwrap().own_picture.is_some());
        test.desk.edit("night");
        test.desk.use_launchers_picture();
        test.desk.save();
        assert!(test.desk.account("night").unwrap().own_picture.is_none());
    }

    #[test]
    fn only_an_account_that_is_not_signed_in_can_be_removed() {
        let mut test = quick();
        test.desk.edit("grizzly");
        test.desk.ask_to_remove();
        assert_eq!(test.draft().account, "grizzly");

        test.desk.edit("jelly");
        test.desk.ask_to_remove();
        test.desk.yes();
        test.finish();
        assert!(test.desk.account("jelly").is_none());
        assert_eq!(test.note(), "Jellyfish was removed.");
        assert_eq!(test.desk.picked.as_deref(), Some("night"));
    }

    enum Fails {
        All { crash: bool },
        Actions,
        Tcno(Problem),
    }

    /// Runs like the demo, but fails the selected calls.
    struct Broken(Demo, Fails);

    impl Backend for Broken {
        fn clock(&self) -> &dyn raswitcher_core::os::Clock {
            self.0.clock()
        }
        fn content(&self) -> Content {
            self.0.content()
        }
        fn relabel(&self, a: &Address, l: Option<String>, p: Option<Picture>) -> Result<()> {
            match self.1 {
                Fails::All { .. } => Err(Problem::AccountListUnreadable.into()),
                _ => self.0.relabel(a, l, p),
            }
        }
        fn save_settings(&self, s: Settings) -> Result<()> {
            match self.1 {
                Fails::All { .. } => Err(Problem::AccountListUnreadable.into()),
                _ => self.0.save_settings(s),
            }
        }
        fn clear_stats(&self) -> Result<()> {
            match self.1 {
                Fails::All { .. } => Err(Problem::AccountListUnreadable.into()),
                _ => self.0.clear_stats(),
            }
        }
        fn show_launcher(&self, id: &str, shown: bool) -> Result<()> {
            match self.1 {
                Fails::Tcno(_) => self.0.show_launcher(id, shown),
                _ => Err(Problem::AccountListUnreadable.into()),
            }
        }
        fn choose_launcher_program(&self, id: &str) -> Result<bool> {
            match self.1 {
                Fails::Tcno(_) => self.0.choose_launcher_program(id),
                _ => Err(Problem::AccountListUnreadable.into()),
            }
        }
        fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
            match self.1 {
                Fails::All { .. } => Err(Problem::AccountListUnreadable.into()),
                _ => self.0.known_microsoft_accounts(),
            }
        }
        fn add_microsoft_account(&self, id: &str) -> Result<String> {
            match self.1 {
                Fails::Tcno(_) => self.0.add_microsoft_account(id),
                _ => Err(Problem::AccountListUnreadable.into()),
            }
        }
        fn tcno_accounts(&self) -> Result<crate::worker::TcnoList> {
            match &self.1 {
                Fails::All { .. } => Err(Problem::AccountListUnreadable.into()),
                Fails::Actions => self.0.tcno_accounts(),
                Fails::Tcno(problem) => Err(problem.clone().into()),
            }
        }
        fn choose_picture(&self) -> Option<Vec<u8>> {
            None
        }
        fn run(&self, job: &Job, talk: &Talk) -> Result<Done, Stopped> {
            match self.1 {
                Fails::All { crash } => {
                    assert!(!crash, "a job that crashes");
                    Err(Error::unexpected("something else").into())
                }
                _ => self.0.run(job, talk),
            }
        }
    }

    #[test]
    fn a_job_that_crashes_or_fails_is_told() {
        for crash in [true, false] {
            let mut test = with(Broken(Demo::mockup(), Fails::All { crash }));
            for _ in 0..2 {
                test.desk.switch_to_picked();
                test.finish();
                assert!(matches!(
                    &test.desk.mode,
                    Mode::Asking(asking) if matches!(
                        &**asking,
                        Asking::Stopped(Trouble { problem: Problem::SwitchFailed, .. })
                    )
                ));
                test.desk.no();
            }
            test.desk.edit("night");
            test.desk.type_label("Moon");
            test.desk.save();
            assert_eq!(test.note(), texts::NOT_SAVED);
        }
    }

    #[test]
    fn a_switch_that_is_not_confirmed_says_so() {
        let mut test = quick();
        test.desk.switch_to_picked();
        while test
            .reports
            .recv_timeout(Duration::from_secs(10))
            .is_ok_and(|report| !matches!(report, Report::Ended(_)))
        {}
        let done = Done::Switched {
            confirmation: Confirmation::NotConfirmed,
            game_started: false,
        };
        test.desk.report(Report::Ended(Ok(done)));
        assert_eq!(
            test.note(),
            "Steam is still starting. The account is not confirmed yet."
        );
    }

    #[test]
    fn only_a_confirmed_switch_counts_when_stats_are_enabled() {
        let mut test = quick();
        let before = test.desk.content.launcher("steam").unwrap().switches;
        test.desk.switch_to_picked();
        test.finish();
        assert_eq!(
            test.desk.content.launcher("steam").unwrap().switches,
            before + 1
        );
        assert_eq!(test.desk.account("jelly").unwrap().uses, 34);

        let backend = test.desk.backend.clone();
        let mut settings = test.desk.content.settings.unwrap();
        settings.stats = false;
        backend.save_settings(settings).unwrap();
        test.desk.content = backend.content();
        test.desk.pick("night");
        test.desk.switch_to_picked();
        test.finish();
        assert_eq!(
            test.desk.content.launcher("steam").unwrap().switches,
            before + 1
        );
        assert_eq!(test.desk.account("night").unwrap().uses, 12);
    }

    #[test]
    fn clearing_stats_keeps_last_used_and_sets_the_day() {
        let mut test = quick();
        let used = test.desk.account("jelly").unwrap().last_used;
        test.desk.open_page(Page::Stats);
        test.desk.clear_stats();
        assert!(test.desk.stats_clear_armed);
        test.desk.clear_stats();
        assert!(!test.desk.stats_clear_armed);
        assert_eq!(test.desk.content.total_switches(), 0);
        assert_eq!(test.desk.account("jelly").unwrap().uses, 0);
        assert_eq!(test.desk.account("jelly").unwrap().last_used, used);
        assert_eq!(
            test.desk.content.stats_since,
            Some(test.desk.backend.clock().now().date())
        );
    }

    #[test]
    fn list_page_errors_are_shown_apart_from_empty_lists() {
        let mut test = with(Broken(Demo::mockup(), Fails::All { crash: false }));

        test.desk.open_page(Page::Launchers);
        test.desk.show_launcher("epic", false);
        assert_eq!(test.desk.page_note.as_deref(), Some(texts::NOT_SAVED));
        test.desk
            .program_chosen(Err(Problem::AccountListUnreadable.into()));
        assert_eq!(test.desk.page_note.as_deref(), Some(texts::NOT_SAVED));

        test.desk.open_launcher("store");
        assert_eq!(test.desk.page_note, None);
        test.desk.add();
        assert_eq!(test.desk.page, Page::Known);
        assert!(test.desk.known_accounts.is_empty());
        assert_eq!(
            test.desk.known_error.as_deref(),
            Some(texts::KNOWN_NOT_READ)
        );

        test.desk.open_import();
        assert_eq!(test.desk.page, Page::Import);
        assert!(test.desk.import_accounts.is_empty());
        assert_eq!(
            test.desk.import_error.as_deref(),
            Some(texts::TCNO_NOT_READ)
        );

        let mut test = with(Broken(Demo::mockup(), Fails::Actions));
        test.desk.open_launcher("store");
        test.desk.add();
        test.desk.add_known_account("puid-lioness");
        assert_eq!(test.desk.page, Page::Known);
        assert_eq!(test.desk.page_note.as_deref(), Some(texts::NOT_SAVED));

        test.desk.open_import();
        assert_eq!(test.desk.page_note, None);
    }

    #[test]
    fn tcno_problem_errors_use_design_sentences() {
        for (problem, expected) in [
            (
                Problem::TcnoNotFound,
                "TcNo was not found. Choose its folder.",
            ),
            (
                Problem::TcnoEncrypted,
                "TcNo has encrypted its accounts. Turn this off in TcNo, then import again.",
            ),
        ] {
            let mut test = with(Broken(Demo::mockup(), Fails::Tcno(problem)));
            test.desk.open_import();
            assert_eq!(test.desk.import_error.as_deref(), Some(expected));
        }
    }

    #[test]
    fn needs_sign_in_import_row_cannot_be_selected() {
        let mut test = quick();
        test.desk.open_import();
        test.desk.import_accounts.push(TcnoAccount {
            launcher: "Origin".into(),
            launcher_name: "Origin".into(),
            id: "o1".into(),
            name: "Bad".into(),
            used: String::new(),
            state: TcnoState::NeedsSignIn,
        });
        let before = test.desk.import_selected_count();
        test.desk.toggle_import("Origin", "o1");
        assert_eq!(test.desk.import_selected_count(), before);
    }

    impl Desk {
        fn waits_or_done(&self) -> bool {
            !matches!(&self.mode, Mode::Working(working) if !working.waits())
        }
    }
}
