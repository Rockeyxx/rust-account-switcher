//! Connects the window to the jobs and paints what the desk says.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use raswitcher_core::{dates::Ago, error::Problem, os::Clock};
use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, PlatformError, SharedString,
    Timer, TimerMode, VecModel,
};
use time::OffsetDateTime;

use crate::{
    desk::{Asking, Desk, Draft, Focus, Mode, Trouble, Working},
    menu,
    pictures::{Gallery, Place},
    place,
    start::Message,
    texts::{self, Names, Question, Sign},
    tray::Tray,
    ui::{
        self, AccountItem, App, Glyphs, LauncherItem, Level, MenuAction, Page, Pin, State, Status,
    },
    views::{
        Account, Content, Kind, Launcher, Life, OnClose, RENEWABLE, Renewal, Settings,
        launcher_icon,
    },
    worker::{Backend, Job, PictureLoader, Report, Task, TcnoId, Wish},
};

/// How often the seconds of a running job are painted.
const TICK: Duration = Duration::from_millis(100);

/// How often the daily check looks at the logins.
const LOOK: Duration = Duration::from_secs(60);

/// How long a new copy of the app waits until this one has done what it asked for.
const HEARD: Duration = Duration::from_secs(2);

/// What the app shows after its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opening {
    /// The window, and the icon next to the clock if the user wants that.
    Window,
    /// The window, for the Renew button of the notification with this code.
    Renew(String),
    /// Only the icon.
    Icon,
    /// Nothing to see. The app does the daily check and ends.
    Daily,
    /// Only the window, for this one job or for the problem that the backend begins with.
    OneJob(Option<Job>),
}

/// Whether there is an icon next to the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Icon {
    /// The app ends with its window.
    Never,
    /// As the user has set what stays when the window closes.
    AsSet,
    /// Windows has started the app, and nothing else is there to see.
    Always,
}

/// The window of the app, open or closed.
pub struct Window {
    ui: App,
    table: Rc<Table>,
}

/// Everything that a callback of the window needs.
struct Table {
    ui: slint::Weak<App>,
    backend: Arc<dyn Backend>,
    desk: RefCell<Desk>,
    loader: PictureLoader,
    reports: mpsc::Receiver<Report>,
    gallery: Gallery,
    /// Runs only during a job.
    clock: Timer,
    icon: Cell<Icon>,
    tray: RefCell<Option<Tray>>,
    /// Not in the tests, which would put an icon on the PC of the developer.
    has_taskbar: Cell<bool>,
    /// Nobody has asked for anything, because Windows has started the app or the daily check. So a
    /// question waits until the user opens the window.
    is_quiet: Cell<bool>,
    /// Runs only during the daily check.
    looks: Timer,
    /// The app is there only for the daily check, without a window and without an icon.
    only_checks: Cell<bool>,
    /// The first question of this start was not asked yet.
    has_to_begin: Cell<bool>,
    /// The app is ending and cannot do anything for a new copy any more.
    is_gone: Arc<AtomicBool>,
}

impl Window {
    pub fn new(backend: Arc<dyn Backend>) -> Result<Self, PlatformError> {
        let ui = App::new()?;
        let (sender, reports) = mpsc::channel();
        let weak = ui.as_weak();
        let wake = move || {
            // Without an event loop, as in the tests, somebody else calls `reported`.
            let _ = weak.upgrade_in_event_loop(|ui| ui.global::<State>().invoke_reported());
        };
        let table = Rc::new(Table {
            ui: ui.as_weak(),
            loader: PictureLoader::start(Arc::clone(&backend), sender.clone(), wake.clone()),
            desk: RefCell::new(Desk::new(Arc::clone(&backend), sender, wake)),
            backend,
            reports,
            gallery: Gallery::default(),
            clock: Timer::default(),
            icon: Cell::new(Icon::Never),
            tray: RefCell::default(),
            has_taskbar: Cell::new(false),
            is_quiet: Cell::new(false),
            looks: Timer::default(),
            only_checks: Cell::new(false),
            has_to_begin: Cell::new(false),
            is_gone: Arc::default(),
        });
        let window = Self { ui, table };
        window
            .ui
            .global::<State>()
            .set_app_name(raswitcher_core::APP_NAME.into());
        window.connect();
        window.paint();
        Ok(window)
    }

    pub fn ui(&self) -> &App {
        &self.ui
    }

    /// Returns when the user has left the app and no job is running any more.
    pub fn run(&self, opening: Opening) -> Result<(), PlatformError> {
        let table = Rc::downgrade(&self.table);
        place::watch_focus(self.ui.window(), move || {
            if let Some(table) = table.upgrade() {
                let desk = table.desk.borrow();
                desk.read_again();
                desk.look_for_update();
            }
        });
        self.table.has_taskbar.set(true);
        self.begin(opening)?;
        slint::run_event_loop_until_quit()
    }

    /// The window with made-up accounts has no icon, so the app ends with it.
    #[cfg(feature = "demo")]
    pub fn run_demo(&self) -> Result<(), PlatformError> {
        self.table.open_window()?;
        slint::run_event_loop_until_quit()
    }

    /// Shows what the start asks for, and puts an interrupted job right before anything else.
    pub fn begin(&self, opening: Opening) -> Result<(), PlatformError> {
        let table = &self.table;
        match opening {
            Opening::OneJob(job) => {
                table.open_window()?;
                table.change(|desk| desk.do_only(job));
                return Ok(());
            }
            Opening::Window => {
                table.icon.set(Icon::AsSet);
                table.open_window()?;
            }
            Opening::Renew(code) => {
                table.icon.set(Icon::AsSet);
                table.open_window()?;
                table.change(|desk| {
                    desk.begin();
                    desk.renew_by_link(&code);
                });
                table.desk.borrow_mut().sync_daily_task();
                return Ok(());
            }
            Opening::Daily => {
                table.only_checks.set(true);
                table.has_to_begin.set(true);
                table.is_quiet.set(true);
                table.begin_check();
                return Ok(());
            }
            Opening::Icon => {
                table.icon.set(Icon::Always);
                table.is_quiet.set(true);
            }
        }
        table.change(Desk::begin);
        table.desk.borrow_mut().sync_daily_task();
        Ok(())
    }

    /// A function for the thread that listens to new copies of the app. It says whether the window
    /// has done what was asked.
    pub fn listener(&self) -> impl Fn(Message) -> bool + Send + 'static {
        let ui = self.ui.as_weak();
        let is_gone = Arc::clone(&self.table.is_gone);
        move |message| {
            let (done, heard) = mpsc::channel();
            let is_gone = Arc::clone(&is_gone);
            let asked = ui.upgrade_in_event_loop(move |ui| {
                // Without an answer the new copy tries to take the place of this one.
                if is_gone.load(Ordering::Relaxed) {
                    return;
                }
                let state = ui.global::<State>();
                match message {
                    Message::Show | Message::Renew(_) => {
                        state.invoke_open_window();
                        if !ui.window().is_visible() {
                            return;
                        }
                        if let Message::Renew(code) = message {
                            state.invoke_renew_by_link(code.into());
                        }
                    }
                    Message::Quit => state.invoke_quit(),
                    Message::Daily => state.invoke_begin_check(),
                }
                let _ = done.send(());
            });
            asked.is_ok() && heard.recv_timeout(HEARD).is_ok()
        }
    }

    /// Whether the app has nothing left to do.
    pub fn is_over(&self) -> bool {
        self.table.desk.borrow().is_over()
    }

    /// What a click on an account in the menu of the icon does.
    pub fn switch_from_icon(&self, launcher: &str, account: &str) {
        self.table.switch_from_icon(launcher, account);
    }

    /// Writes everything that has changed into the window.
    pub fn paint(&self) {
        self.table.paint(&self.ui);
    }

    /// A function that changes what the window shows and paints it.
    pub fn changer(&self) -> impl Fn(&dyn Fn(&mut Desk)) + 'static {
        let table = Rc::clone(&self.table);
        move |change| table.change(change)
    }

    fn connect(&self) {
        let state = self.ui.global::<State>();
        macro_rules! connect {
            ($($on:ident($($value:ident: $kind:ty),*) => $change:expr;)*) => {$({
                let table = Rc::clone(&self.table);
                let change = $change;
                state.$on(move |$($value: $kind),*| table.change(|desk| change(desk $(, $value.clone())*)));
            })*};
        }
        connect! {
            on_open_launcher(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.open_launcher(&id);
            on_open_page(page: Page) => Desk::open_page;
            on_pick(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.pick(&id);
            on_pick_next(forward: bool) => Desk::pick_next;
            on_search(text: SharedString) => |desk: &mut Desk, text: SharedString| desk.search(&text);
            on_switch_to(id: SharedString) => |desk: &mut Desk, id: SharedString| {
                if id.is_empty() { desk.switch_to_picked() } else { desk.switch(&id) }
            };
            on_edit(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.edit(&id);
            on_open_menu(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.open_menu(&id);
            on_close_menu() => Desk::close_menu;
            on_do_in_menu(action: MenuAction, game: i32) => Desk::do_in_menu;
            on_add() => Desk::add;
            on_renew_all() => Desk::renew;
            on_renew_by_link(code: SharedString) => |desk: &mut Desk, code: SharedString| desk.renew_by_link(&code);
            on_show_example() => |desk: &mut Desk| desk.show_example();
            on_install_update() => Desk::update;
            on_cancel_job() => |desk: &mut Desk| desk.wish(Wish::Cancel);
            on_signed_in() => |desk: &mut Desk| desk.wish(Wish::SignedIn);
            on_type_label(text: SharedString) => |desk: &mut Desk, text: SharedString| desk.type_label(&text);
            on_use_own_picture() => Desk::use_launchers_picture;
            on_remove() => Desk::ask_to_remove;
            on_save_settings() => {
                let ui = self.ui.as_weak();
                move |desk: &mut Desk| {
                    if let Some(ui) = ui.upgrade() {
                        desk.change_settings(chosen(&ui.global::<State>().get_settings()));
                    }
                }
            };
            on_clear_stats() => Desk::clear_stats;
            on_show_launcher(id: SharedString, shown: bool) => |desk: &mut Desk, id: SharedString, shown| desk.show_launcher(&id, shown);
            on_add_known_account(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.add_known_account(&id);
            on_sign_in_another() => Desk::sign_in_another;
            on_open_import() => Desk::open_import;
            on_toggle_import(launcher: SharedString, id: SharedString) => |desk: &mut Desk, launcher: SharedString, id: SharedString| desk.toggle_import(&launcher, &id);
            on_run_import() => Desk::run_import;
            on_save() => Desk::save;
            on_cancel_edit() => Desk::cancel_edit;
        }
        let ui = self.ui.as_weak();
        state.on_find_game(move |typed, at| {
            let ui = ui.upgrade();
            let items = ui.map(|ui| ui.global::<State>().get_menu());
            let items: Vec<_> = items.iter().flat_map(ModelRc::iter).collect();
            let found = menu::find_game(&items, &typed, usize::try_from(at).unwrap_or(0));
            found.map_or(-1, |at| at as i32)
        });
        let table = Rc::clone(&self.table);
        state.on_answer(move |yes| table.answer(yes));
        let table = Rc::clone(&self.table);
        state.on_open_window(move || {
            // Without a window there is nothing that could tell the user more.
            let _ = table.open_window();
        });
        let table = Rc::clone(&self.table);
        state.on_quit(move || table.change(Desk::quit));
        let table = Rc::clone(&self.table);
        state.on_begin_check(move || table.begin_check());
        let table = Rc::clone(&self.table);
        self.ui.window().on_close_requested(move || {
            table.close_window();
            CloseRequestResponse::HideWindow
        });
        let table = Rc::clone(&self.table);
        state.on_choose_launcher_program(move |id| {
            if !table.desk.borrow().working() {
                let chosen = table.backend.choose_launcher_program(&id);
                table.change(|desk| desk.program_chosen(chosen));
            }
        });
        let table = Rc::clone(&self.table);
        state.on_choose_tcno_folder(move || {
            // The dialog comes first, because the window goes on working behind it.
            if !table.desk.borrow().working() {
                let chosen = table.backend.choose_tcno_folder();
                table.change(|desk| desk.tcno_folder_chosen(chosen));
            }
        });
        let table = Rc::clone(&self.table);
        state.on_choose_picture(move || {
            // The dialog comes first, because the window goes on working behind it.
            if let Some(file) = table.backend.choose_picture() {
                table.change(|desk| desk.use_picture(&file));
            }
        });
        let table = Rc::clone(&self.table);
        state.on_reported(move || {
            let mut can_miss_pictures = false;
            table.change(|desk| {
                for report in table.reports.try_iter() {
                    can_miss_pictures |= matches!(report, Report::Read | Report::Ended(_));
                    desk.report(report);
                }
            });
            if can_miss_pictures {
                table.loader.look();
            }
        });
    }
}

impl Table {
    fn change(self: &Rc<Self>, change: impl FnOnce(&mut Desk)) {
        let mut desk = self.desk.borrow_mut();
        change(&mut desk);
        desk.go_on();
        drop(desk);
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        self.paint(&ui);
        self.after_check(&ui);
        let desk = self.desk.borrow();
        let (leaves, over, asks) = (desk.leaves(), desk.is_over(), desk.asking());
        drop(desk);
        if leaves {
            self.hide(&ui);
        } else if asks && !self.is_quiet.get() && !ui.window().is_visible() {
            // A switch from the icon has met a question or a problem.
            let _ = self.open_window();
        }
        if over {
            self.is_gone.store(true, Ordering::Relaxed);
            // In the tests there is no event loop.
            let _ = slint::quit_event_loop();
        }
    }

    /// Windows has started the daily check.
    fn begin_check(self: &Rc<Self>) {
        let table = Rc::downgrade(self);
        self.looks.start(TimerMode::Repeated, LOOK, move || {
            if let Some(table) = table.upgrade() {
                table.change(Desk::look_at_logins);
            }
        });
        self.change(Desk::begin_check);
    }

    /// What follows when the daily check has ended.
    fn after_check(self: &Rc<Self>, ui: &App) {
        if !self.desk.borrow_mut().check_is_over() {
            return;
        }
        self.looks.stop();
        if self.only_checks.get() {
            self.desk.borrow_mut().leave();
            return;
        }
        // An automatic renewal can have left something that only the user can put right.
        if !ui.window().is_visible() {
            self.is_quiet.set(true);
        }
        self.desk.borrow_mut().begin_after_check();
        self.paint(ui);
    }

    /// The answer to the question on the display.
    fn answer(self: &Rc<Self>, yes: bool) {
        let missing = self.desk.borrow().misses_program().map(str::to_owned);
        if let (true, Some(launcher)) = (yes, missing) {
            // The dialog comes first, because the window goes on working behind it.
            match self.backend.choose_launcher_program(&launcher) {
                Ok(true) => {}
                Ok(false) => return,
                Err(_) => return self.change(|desk| desk.note = Some(texts::NOT_SAVED.into())),
            }
        }
        self.change(|desk| if yes { desk.yes() } else { desk.no() });
    }

    // The window and the icon

    /// Opens the window or brings it to the front. The app goes on, also if it was about to end.
    fn open_window(self: &Rc<Self>) -> Result<(), PlatformError> {
        let Some(ui) = self.ui.upgrade() else {
            return Ok(());
        };
        self.is_quiet.set(false);
        if self.only_checks.take() && self.icon.get() == Icon::Never {
            self.icon.set(Icon::AsSet);
        }
        self.desk.borrow_mut().stay();
        if self.has_to_begin.take() {
            let mut desk = self.desk.borrow_mut();
            desk.begin();
            desk.sync_daily_task();
        }
        self.paint(&ui);
        let window = ui.window();
        if !window.is_visible() {
            place::restore(window, self.backend.opened_last().1);
            ui.show()?;
        }
        window.set_minimized(false);
        self.loader.window_is_open(true);
        // The system has the window only after the event loop has begun.
        let _ = self.ui.upgrade_in_event_loop(|ui| {
            let window = ui.window();
            ui.global::<State>()
                .set_round(crate::os::round_corners(window));
            place::keep_on_screen(window);
            crate::os::to_front(window);
        });
        Ok(())
    }

    /// The user has pressed Close.
    fn close_window(self: &Rc<Self>) {
        if self.icon.get() != Icon::Never && self.keeps_running() {
            self.change(Desk::put_away);
            if let Some(ui) = self.ui.upgrade() {
                self.hide(&ui);
            }
        } else {
            self.change(Desk::quit);
        }
    }

    fn hide(&self, ui: &App) {
        self.loader.window_is_open(false);
        if ui.window().is_visible() {
            let launcher = self.desk.borrow().open_now().to_owned();
            self.backend
                .remember(&launcher, place::of_window(ui.window()));
            let _ = ui.hide();
        }
    }

    /// The setting "When I close this window".
    fn keeps_running(&self) -> bool {
        let settings = self.desk.borrow().content.settings.unwrap_or_default();
        settings.on_close == OnClose::Icon
    }

    fn show_icon(self: &Rc<Self>, content: &Content, now: OffsetDateTime, leaves: bool) {
        let wanted = match self.icon.get() {
            Icon::Never => false,
            Icon::AsSet => self.keeps_running(),
            Icon::Always => true,
        };
        if wanted && self.has_taskbar.get() && self.tray.borrow().is_none() {
            match self.new_tray() {
                Ok(tray) => *self.tray.borrow_mut() = Some(tray),
                // Nobody could open the window again, so the app ends with it.
                Err(_) => self.icon.set(Icon::Never),
            }
        }
        if let Some(tray) = &*self.tray.borrow() {
            tray.show(content, now, wanted && !leaves);
        }
    }

    /// The icon belongs to the table, so it must not keep the table alive.
    fn new_tray(self: &Rc<Self>) -> Result<Tray, PlatformError> {
        let (open, quit, switch) = (
            Rc::downgrade(self),
            Rc::downgrade(self),
            Rc::downgrade(self),
        );
        Tray::new(
            move || {
                if let Some(table) = open.upgrade() {
                    let _ = table.open_window();
                }
            },
            move || {
                if let Some(table) = quit.upgrade() {
                    table.change(Desk::quit);
                }
            },
            move |launcher, account| {
                if let Some(table) = switch.upgrade() {
                    table.switch_from_icon(launcher, account);
                }
            },
        )
    }

    /// The switch runs without the window. If a job is running or a question waits, the user gets to
    /// see that instead.
    fn switch_from_icon(self: &Rc<Self>, launcher: &str, account: &str) {
        self.is_quiet.set(false);
        let is_free = {
            let desk = self.desk.borrow();
            !desk.working() && !desk.asking()
        };
        if is_free {
            self.change(|desk| {
                desk.open_launcher(launcher);
                desk.switch(account);
            });
        } else {
            let _ = self.open_window();
        }
    }

    fn paint(self: &Rc<Self>, ui: &App) {
        let painter = Painter {
            state: ui.global::<State>(),
            glyphs: ui.global::<Glyphs>(),
            gallery: &self.gallery,
            clock: self.backend.clock(),
            now: self.backend.clock().now(),
            scale: ui.window().scale_factor(),
            warn_days: self
                .desk
                .borrow()
                .content
                .settings
                .unwrap_or_default()
                .warn_days,
        };
        let mut desk = self.desk.borrow_mut();
        let focus = desk.focus.take();
        painter.paint(&desk);
        painter.focus(focus);
        self.keep_time(desk.working());
        let (content, leaves) = (desk.content.clone(), desk.leaves());
        // Windows can call back while it changes the icon.
        drop(desk);
        self.show_icon(&content, painter.now, leaves);
    }

    fn keep_time(self: &Rc<Self>, works: bool) {
        if !works {
            self.clock.stop();
        } else if !self.clock.running() {
            let table = Rc::downgrade(self);
            self.clock.start(TimerMode::Repeated, TICK, move || {
                let Some(table) = table.upgrade() else {
                    return;
                };
                if let (Some(ui), Mode::Working(working)) =
                    (table.ui.upgrade(), &table.desk.borrow().mode)
                {
                    ui.global::<State>().set_clock(working.seconds().into());
                }
            });
        }
    }
}

/// Writes the desk into the window.
struct Painter<'a> {
    state: State<'a>,
    glyphs: Glyphs<'a>,
    gallery: &'a Gallery,
    warn_days: u32,
    clock: &'a dyn Clock,
    now: OffsetDateTime,
    scale: f32,
}

impl Painter<'_> {
    fn paint(&self, desk: &Desk) {
        let state = &self.state;
        state.set_page(desk.page);
        if state.get_query() != desk.query {
            state.set_query(desk.query.as_str().into());
        }
        let update = desk.content.update.map(texts::update_to);
        state.set_update(update.unwrap_or_default().into());
        self.stats(desk);
        self.launcher_catalog(desk);
        self.known_accounts(desk);
        self.import_accounts(desk);
        state.set_page_note(desk.page_note.as_deref().unwrap_or_default().into());
        let launchers = desk.content.launchers.iter().map(launcher_item).collect();
        state.set_launchers(updated(&state.get_launchers(), launchers));

        self.settings(desk);

        let Some(launcher) = desk.launcher() else {
            state.set_status(spoken(Status {
                title: texts::NO_LAUNCHER.into(),
                text: texts::NO_LAUNCHER_YET.into(),
                framed: true,
                ..Status::default()
            }));
            return;
        };
        state.set_launcher(launcher.id.as_str().into());
        self.list(desk, launcher);
        self.foot(desk, launcher);
        self.display(desk, launcher);
        self.menu(desk, launcher);
    }

    fn menu(&self, desk: &Desk, launcher: &Launcher) {
        let state = &self.state;
        let open = desk.menu.as_ref();
        let open = open.and_then(|menu| Some((menu, launcher.account(&menu.account)?)));
        let Some((menu, account)) = open else {
            state.set_menu_open(false);
            return;
        };
        let items = menu::items(menu, launcher, account, launcher.life(account, self.now));
        state.set_menu(updated(&state.get_menu(), items));
        state.set_menu_note(menu::note(menu).into());
        state.set_menu_name(account.shown_name().into());
        state.set_menu_games(!matches!(menu.page, menu::Page::Actions));
        state.set_menu_open(true);
    }

    fn launcher_catalog(&self, desk: &Desk) {
        use crate::ui::LauncherCatalogItem;
        let to_item = |entry: &crate::views::LauncherEntry| LauncherCatalogItem {
            id: entry.id.as_str().into(),
            name: entry.name.as_str().into(),
            icon: svg_icon(entry.icon),
            found: entry.found,
            shown: entry.shown,
        };
        let (found, missing): (Vec<_>, Vec<_>) = desk
            .content
            .all_launchers
            .iter()
            .partition(|entry| entry.found);
        let found = found.into_iter().map(to_item).collect();
        let missing = missing.into_iter().map(to_item).collect();
        let state = &self.state;
        state.set_found_launchers(updated(&state.get_found_launchers(), found));
        state.set_missing_launchers(updated(&state.get_missing_launchers(), missing));
        state.set_can_hide_launcher(desk.content.can_hide_launcher());
    }

    fn known_accounts(&self, desk: &Desk) {
        use crate::ui::KnownAccountItem;
        let items = desk
            .known_accounts
            .iter()
            .map(|account| {
                let letter = account
                    .mail
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map_or_else(|| "?".into(), |c| c.to_uppercase().collect::<String>());
                KnownAccountItem {
                    id: account.id.as_str().into(),
                    mail: account.mail.as_str().into(),
                    letter: letter.into(),
                    here: account.here,
                }
            })
            .collect();
        self.state
            .set_known_accounts(updated(&self.state.get_known_accounts(), items));
        self.state
            .set_known_error(desk.known_error.as_deref().unwrap_or_default().into());
    }

    fn import_accounts(&self, desk: &Desk) {
        use crate::ui::ImportAccountItem;
        use crate::worker::TcnoState;
        let items = desk
            .import_accounts
            .iter()
            .map(|account| {
                let ready = account.state == TcnoState::Ready;
                let selected = ready
                    && desk
                        .import_selected
                        .contains(&(account.launcher.clone(), account.id.clone()));
                let status = match account.state {
                    TcnoState::Ready if desk.import_failed.iter().any(|id| account.is(id)) => {
                        texts::NOT_COPIED
                    }
                    TcnoState::Ready => account.used.as_str(),
                    TcnoState::AlreadyHere => texts::ALREADY_HERE,
                    TcnoState::NeedsSignIn => texts::NEEDS_SIGN_IN,
                    TcnoState::NoLauncher => texts::NO_LAUNCHER_HERE,
                };
                ImportAccountItem {
                    launcher: account.launcher.as_str().into(),
                    launcher_name: account.launcher_name.as_str().into(),
                    id: account.id.as_str().into(),
                    name: account.name.as_str().into(),
                    status: status.into(),
                    ready,
                    selected,
                }
            })
            .collect();
        let count = desk.import_selected_count();
        let state = &self.state;
        state.set_import_accounts(updated(&state.get_import_accounts(), items));
        state.set_import_error(desk.import_error.as_deref().unwrap_or_default().into());
        let unreadable = match desk.import_unreadable.as_slice() {
            [] => String::new(),
            launchers => texts::tcno_unreadable(launchers),
        };
        state.set_import_unreadable(unreadable.into());
        state.set_import_needs_folder(desk.import_needs_folder);
        state.set_import_count(count as i32);
        state.set_import_button(texts::import_button(count).into());
    }

    fn stats(&self, desk: &Desk) {
        use crate::ui::{StatsAccountItem, StatsLauncherItem};
        let state = &self.state;
        let max = desk
            .content
            .launchers
            .iter()
            .map(|l| l.switches)
            .max()
            .unwrap_or(0)
            .max(1) as f32;
        let launchers = desk
            .content
            .stats_launchers()
            .into_iter()
            .map(|row| StatsLauncherItem {
                name: row.launcher.name.as_str().into(),
                icon: logo(row.launcher),
                switches: i32::try_from(row.switches).unwrap_or(i32::MAX),
                bar: (row.switches as f32 / max).min(1.0),
                average: if row.switches == 0 {
                    String::new()
                } else {
                    texts::seconds(row.average)
                }
                .into(),
            })
            .collect();
        state.set_stats_launchers(updated(&state.get_stats_launchers(), launchers));
        let accounts = desk
            .content
            .most_used_accounts()
            .into_iter()
            .map(|row| {
                let (picture, letter) = self.portrait(row.account, Place::Pin);
                StatsAccountItem {
                    name: row.account.shown_name().into(),
                    icon: logo(row.launcher),
                    picture,
                    letter,
                    switches: i32::try_from(row.account.uses).unwrap_or(i32::MAX),
                    bar: (row.account.uses as f32 / max).min(1.0),
                    last: if row.launcher.is_active(row.account) {
                        texts::SIGNED_IN_NOW.into()
                    } else {
                        Ago::of(row.account.last_used, self.clock)
                            .to_string()
                            .into()
                    },
                }
            })
            .collect();
        state.set_stats_accounts(updated(&state.get_stats_accounts(), accounts));
        let total = desk.content.total_switches();
        state.set_stats_enabled(desk.content.settings.unwrap_or_default().stats);
        state.set_stats_has_counts(total > 0);
        state.set_stats_clear(
            if desk.stats_clear_armed {
                texts::CLEAR_CONFIRM
            } else {
                texts::CLEAR
            }
            .into(),
        );
        state.set_stats_summary(
            texts::stats_summary(total, desk.content.stats_since, self.clock).into(),
        );
    }

    fn list(&self, desk: &Desk, launcher: &Launcher) {
        let state = &self.state;
        let found = launcher.found(&desk.query);
        let stop = found.iter().any(|account| {
            launcher.is_active(account) || desk.picked.as_ref() == Some(&account.id)
        });
        let rows = found.iter().map(|a| self.account_item(launcher, a));
        state.set_accounts(updated(&state.get_accounts(), rows.collect()));
        state.set_no_stop(!stop);
        state.set_picked(desk.picked.as_deref().unwrap_or_default().into());
        let has_accounts = !launcher.accounts.is_empty();
        state.set_nothing(texts::empty_list(&launcher.name, &desk.query, has_accounts).into());
        state.set_has_dates(launcher.kind == Kind::Steam);
    }

    fn foot(&self, desk: &Desk, launcher: &Launcher) {
        let due = launcher.renewable(self.now).len();
        let renew = if due == 0 || !desk.content.renews {
            String::new()
        } else {
            texts::renew(due)
        };
        self.state.set_renew(renew.into());
        let picked = desk.picked.as_deref().and_then(|id| launcher.account(id));
        let switch = match &desk.mode {
            Mode::Working(working) => texts::busy(&working.job.task).into(),
            _ => picked.map_or_else(String::new, |account| {
                texts::switch_to(account.shown_name(), launcher.life(account, self.now))
            }),
        };
        self.state.set_switch(switch.into());
    }

    fn display(&self, desk: &Desk, launcher: &Launcher) {
        let state = &self.state;
        let (mode, status) = match &desk.mode {
            Mode::Idle => (ui::Mode::Idle, self.idle(launcher, desk.note.as_deref())),
            Mode::Working(working) => (
                ui::Mode::Job,
                match &working.job.task {
                    Task::Import(chosen) => self.import(desk, chosen, working),
                    _ => self.job(launcher, working, desk.looking()),
                },
            ),
            Mode::Asking(asking) => (ui::Mode::Question, self.question(launcher, asking)),
            Mode::Editing(draft) => (ui::Mode::Edit, self.editor(launcher, draft)),
        };
        state.set_status(spoken(status));
        state.set_mode(mode);
    }

    fn focus(&self, focus: Option<Focus>) {
        let state = &self.state;
        let (focus, row) = match focus {
            None => return,
            Some(Focus::Window) => (ui::Focus::Window, String::new()),
            Some(Focus::Row(id)) => (ui::Focus::Row, id),
            Some(Focus::Label) => (ui::Focus::Label, String::new()),
            Some(Focus::Answer) => (ui::Focus::Answer, String::new()),
        };
        state.set_focus(focus);
        state.set_focus_row(row.into());
        state.set_focus_round(state.get_focus_round().wrapping_add(1));
    }

    fn idle(&self, launcher: &Launcher, note: Option<&str>) -> Status {
        let Some(account) = launcher.active() else {
            let text = note.map_or_else(|| texts::no_account(&launcher.name), Into::into);
            return Status {
                title: texts::NO_ACCOUNT.into(),
                text: text.into(),
                framed: true,
                icon: logo(launcher),
                ..Status::default()
            };
        };
        let life = launcher.life(account, self.now);
        let (number, unit) = match life {
            Life::Days(1) => ("1".into(), "day left on this login"),
            Life::Days(days) => (days.to_string(), "days left on this login"),
            _ => (String::new(), ""),
        };
        let text = note.map_or_else(|| texts::signed_in_to(&launcher.name), Into::into);
        Status {
            text: text.into(),
            number: number.into(),
            unit: unit.into(),
            level: self.level(life),
            ..self.shown(account)
        }
    }

    fn progress(&self, working: &Working) {
        let state = &self.state;
        state.set_lit_before(working.lit_before as i32);
        state.set_lit(working.lit as i32);
        state.set_clock(working.seconds().into());
        state.set_waits(working.waits());
    }

    /// An import shows the account that is being copied. It is not in the list of a launcher yet.
    fn import(&self, desk: &Desk, chosen: &[TcnoId], working: &Working) -> Status {
        self.progress(working);
        let at = working.copying.unwrap_or_default();
        let id = working.copying.and_then(|at| chosen.get(at));
        let account = id.and_then(|id| desk.import_accounts.iter().find(|a| a.is(id)));
        let Some(account) = account else {
            return Status {
                title: texts::IMPORT.into(),
                text: match desk.looking() {
                    true => texts::RENEWAL_FIRST.into(),
                    false => SharedString::default(),
                },
                framed: true,
                glyph: self.glyphs.get_plus(),
                ..Status::default()
            };
        };
        let text = texts::copying(&account.launcher_name, at + 1, chosen.len());
        Status {
            title: account.name.as_str().into(),
            text: text.into(),
            framed: true,
            icon: svg_icon(launcher_icon(&account.launcher)),
            ..Status::default()
        }
    }

    fn job(&self, launcher: &Launcher, working: &Working, waits: bool) -> Status {
        let state = &self.state;
        self.progress(working);
        state.set_asks_for_sign_in(launcher.kind.copies_logins() && working.waits_for_sign_in());

        let target = working.target().and_then(|id| launcher.account(id));
        let task = &working.job.task;
        let mut names = names(launcher, target);
        if let Task::PutBack(_) = task {
            // The launcher shows somebody else, or nobody.
            names.active = names.target;
        }
        let text = match (working.step, working.update) {
            (Some(step), _) => texts::step(step, task, names),
            (None, Some(step)) => texts::update_step(step),
            (None, None) if waits => texts::RENEWAL_FIRST.into(),
            // The second thread has not begun yet. This lasts less than one frame.
            (None, None) => String::new(),
        };
        let status = match (target, task) {
            (Some(account), _) => self.shown(account),
            (None, Task::Add) => Status {
                title: texts::NEW_ACCOUNT.into(),
                framed: true,
                glyph: self.glyphs.get_plus(),
                ..Status::default()
            },
            (None, Task::Update(version)) => Status {
                title: texts::version(*version).into(),
                framed: true,
                glyph: self.glyphs.get_swap(),
                ..Status::default()
            },
            (None, _) => Status {
                title: launcher.name.as_str().into(),
                framed: true,
                icon: logo(launcher),
                ..Status::default()
            },
        };
        Status {
            text: text.into(),
            ..status
        }
    }

    fn question(&self, launcher: &Launcher, asking: &Asking) -> Status {
        let (question, removed) = match asking {
            Asking::Remove(id) => {
                let account = launcher.account(id);
                let name = account.map(Account::shown_name).unwrap_or_default();
                (texts::remove(name, launcher), account)
            }
            Asking::Stopped(trouble) => (
                texts::problem(&trouble.problem, blamed(launcher, trouble)),
                None,
            ),
            Asking::BadPicture(_) => {
                let problem = raswitcher_core::error::Problem::PictureUnusable;
                (texts::problem(&problem, names(launcher, None)), None)
            }
        };
        let Question {
            sign,
            title,
            mut text,
            no,
            yes,
        } = question;
        if let Asking::Stopped(trouble) = asking
            && trouble.problem == Problem::LoginUnusable
            && matches!(trouble.again.task, Task::Switch(_, Some(_)))
        {
            text = format!("{text} {}", texts::WISH_DOES_NOT_COUNT);
        }
        self.state.set_no(no.into());
        self.state.set_yes(yes.unwrap_or_default().into());
        let status = removed.map_or_else(
            || Status {
                framed: true,
                glyph: match sign {
                    Sign::Game => self.glyphs.get_game(),
                    Sign::Warning => self.glyphs.get_warning(),
                    Sign::Shield => self.glyphs.get_shield(),
                },
                ..Status::default()
            },
            |account| self.shown(account),
        );
        Status {
            title: title.into(),
            text: text.into(),
            ..status
        }
    }

    fn editor(&self, launcher: &Launcher, draft: &Draft) -> Status {
        let state = &self.state;
        let Some(account) = launcher.account(&draft.account) else {
            return Status::default();
        };
        if state.get_label() != draft.label {
            state.set_label(draft.label.as_str().into());
        }
        state.set_own_name(account.name.as_str().into());
        let own_picture = match draft.own_picture {
            Some(_) => texts::own_picture(&launcher.name),
            None => String::new(),
        };
        state.set_own_picture(own_picture.into());
        state.set_removable(!draft.fresh && !launcher.is_active(account));
        state.set_fresh(draft.fresh);
        let text = if draft.fresh {
            texts::first_label(&launcher.name)
        } else {
            texts::own_name(&launcher.name, &account.name)
        };
        let edited = Account {
            own_picture: draft.own_picture.clone(),
            ..account.clone()
        };
        Status {
            text: text.into(),
            ..self.shown(&edited)
        }
    }

    /// Name and picture of an account on the display.
    fn shown(&self, account: &Account) -> Status {
        let (picture, letter) = self.portrait(account, Place::Display);
        Status {
            title: account.shown_name().into(),
            picture,
            letter,
            ..Status::default()
        }
    }

    fn account_item(&self, launcher: &Launcher, account: &Account) -> AccountItem {
        let life = launcher.life(account, self.now);
        let (picture, letter) = self.portrait(account, Place::Row);
        AccountItem {
            id: account.id.as_str().into(),
            name: account.shown_name().into(),
            detail: account.detail().into(),
            used: Ago::of(account.last_used, self.clock).to_string().into(),
            days: texts::days(life).into(),
            left: life.part_left(),
            level: self.level(life),
            active: launcher.is_active(account),
            picture,
            letter,
        }
    }

    fn settings(&self, desk: &Desk) {
        let state = &self.state;
        state.set_has_settings(desk.content.settings.is_some());
        let settings = desk.content.settings.unwrap_or_default();
        state.set_settings(ui::Settings {
            warn: settings.warn,
            warn_days: settings.warn_days as i32,
            renew_away: settings.renew == Renewal::Away,
            quit_on_close: settings.on_close == OnClose::Quit,
            start_with_windows: settings.start_with_windows,
            stats: settings.stats,
        });
        let steam = desk
            .content
            .launchers
            .iter()
            .find(|l| l.kind == Kind::Steam);
        let ending = steam.map(|l| l.ending(self.now)).unwrap_or_default();
        let named: Vec<_> = ending
            .iter()
            .map(|(a, days)| (a.shown_name(), *days))
            .collect();
        state.set_warnings(texts::warnings(&named, settings.warn_days, settings.warn).into());
        let last = ending.iter().take_while(|(_, days)| *days < RENEWABLE);
        let pins = last.map(|&(account, days)| {
            let (picture, letter) = self.portrait(account, Place::Pin);
            Pin {
                at: days as f32 / RENEWABLE as f32,
                level: self.level(Life::Days(days)),
                picture,
                letter,
            }
        });
        state.set_pins(updated(&state.get_pins(), pins.collect()));
    }

    fn level(&self, life: Life) -> Level {
        match life {
            Life::None => Level::None,
            Life::Unknown => Level::Unknown,
            Life::Ended => Level::Ended,
            Life::Days(days) if days >= RENEWABLE => Level::Fine,
            Life::Days(days) if days <= self.warn_days => Level::Urgent,
            Life::Days(_) => Level::Soon,
        }
    }

    /// The picture, or the letter in its place.
    fn portrait(&self, account: &Account, place: Place) -> (Image, SharedString) {
        match account.shown_picture() {
            Some(picture) => {
                let drawn = self.gallery.draw(picture, place, self.scale);
                (drawn, SharedString::new())
            }
            None => (Image::default(), account.letter().into()),
        }
    }
}

fn names<'a>(launcher: &'a Launcher, target: Option<&'a Account>) -> Names<'a> {
    Names {
        launcher,
        active: launcher.active().map(Account::shown_name),
        target: target.map(Account::shown_name),
    }
}

/// The names for a problem. The account from before the job comes first, because the launcher may show
/// another one by now.
fn blamed<'a>(launcher: &'a Launcher, trouble: &'a Trouble) -> Names<'a> {
    use Problem::{AlreadySignedIn, Interrupted, PreviousNotPutBack};
    let account = trouble.again.task.account();
    let names = names(launcher, account.and_then(|id| launcher.account(id)));
    let previous = trouble.previous.as_deref();
    let only_previous = matches!(
        trouble.problem,
        Interrupted | AlreadySignedIn | PreviousNotPutBack
    );
    Names {
        active: previous.or(names.active.filter(|_| !only_previous)),
        ..names
    }
}

fn spoken(mut status: Status) -> Status {
    let number = format!("{} {}", status.number, status.unit);
    status.spoken = texts::spoken([&status.title, &status.text, &number]).into();
    status
}

fn launcher_item(launcher: &Launcher) -> LauncherItem {
    LauncherItem {
        id: launcher.id.as_str().into(),
        name: launcher.name.as_str().into(),
        short: texts::short_name(&launcher.name).into(),
        icon: logo(launcher),
        count: launcher.accounts.len() as i32,
    }
}

pub(crate) fn logo(launcher: &Launcher) -> Image {
    svg_icon(launcher.icon)
}

/// Reuses one `Image` per static SVG icon so unchanged rows compare equal across paints.
fn svg_icon(bytes: &'static [u8]) -> Image {
    thread_local! {
        static CACHE: RefCell<HashMap<(usize, usize), Image>> = RefCell::new(HashMap::new());
    }
    let key = (bytes.as_ptr() as usize, bytes.len());
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| Image::load_from_svg_data(bytes).unwrap_or_default())
            .clone()
    })
}

/// The settings as the window has them.
fn chosen(settings: &ui::Settings) -> Settings {
    Settings {
        warn: settings.warn,
        warn_days: settings.warn_days.unsigned_abs(),
        renew: if settings.renew_away {
            Renewal::Away
        } else {
            Renewal::Off
        },
        on_close: if settings.quit_on_close {
            OnClose::Quit
        } else {
            OnClose::Icon
        },
        start_with_windows: settings.start_with_windows,
        stats: settings.stats,
    }
}

/// Changes only the rows that differ, so that the others keep their focus and animations.
pub(crate) fn updated<T: Clone + PartialEq + 'static>(
    old: &ModelRc<T>,
    rows: Vec<T>,
) -> ModelRc<T> {
    let Some(model) = old.as_any().downcast_ref::<VecModel<T>>() else {
        return ModelRc::new(VecModel::from(rows));
    };
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (place, row) in rows.into_iter().enumerate() {
        match model.row_data(place) {
            None => model.push(row),
            Some(before) if before != row => model.set_row_data(place, row),
            Some(_) => {}
        }
    }
    old.clone()
}
