//! Connects the window to the jobs and paints what the desk says.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, mpsc},
    time::Duration,
};

use raswitcher_core::{dates::Ago, os::Clock};
use slint::{
    ComponentHandle, Image, Model, ModelRc, PlatformError, SharedString, Timer, TimerMode, VecModel,
};
use time::OffsetDateTime;

use crate::{
    desk::{Asking, Desk, Draft, Focus, Mode, Working},
    pictures::{Gallery, Place},
    texts::{self, Names, Question, Sign},
    ui::{self, AccountItem, App, Glyphs, LauncherItem, Level, Page, Pin, State, Status},
    views::{Account, Kind, Launcher, Life, OnClose, RENEWABLE, Renewal, Settings},
    worker::{Backend, Report, Wish},
};

/// How often the seconds of a running job are painted.
const TICK: Duration = Duration::from_millis(100);

/// The open window. It closes when this is dropped.
pub struct Window {
    ui: App,
    table: Rc<Table>,
}

/// Everything that a callback of the window needs.
struct Table {
    ui: slint::Weak<App>,
    backend: Arc<dyn Backend>,
    desk: RefCell<Desk>,
    reports: mpsc::Receiver<Report>,
    gallery: Gallery,
    /// Runs only during a job.
    clock: Timer,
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
            desk: RefCell::new(Desk::new(Arc::clone(&backend), sender, wake)),
            backend,
            reports,
            gallery: Gallery::default(),
            clock: Timer::default(),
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

    /// Shows the window and returns when the user has closed it.
    pub fn run(&self) -> Result<(), PlatformError> {
        self.ui.show()?;
        // Windows has the window only after the event loop has begun.
        let round = self.ui.as_weak().upgrade_in_event_loop(|ui| {
            let round = crate::os::round_corners(ui.window());
            ui.global::<State>().set_round(round);
        });
        round.map_err(|error| PlatformError::Other(error.to_string()))?;
        slint::run_event_loop()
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
            on_add() => Desk::add;
            on_renew_all() => Desk::renew;
            on_install_update() => Desk::update;
            on_cancel_job() => |desk: &mut Desk| desk.wish(Wish::Cancel);
            on_signed_in() => |desk: &mut Desk| desk.wish(Wish::SignedIn);
            on_answer(yes: bool) => |desk: &mut Desk, yes| if yes { desk.yes() } else { desk.no() };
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
            on_choose_launcher_program(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.choose_launcher_program(&id);
            on_add_known_account(id: SharedString) => |desk: &mut Desk, id: SharedString| desk.add_known_account(&id);
            on_sign_in_another() => Desk::sign_in_another;
            on_save() => Desk::save;
            on_cancel_edit() => Desk::cancel_edit;
        }
        let table = Rc::clone(&self.table);
        state.on_choose_picture(move || {
            // The dialog comes first, because the window goes on working behind it.
            if let Some(file) = table.backend.choose_picture() {
                table.change(|desk| desk.use_picture(&file));
            }
        });
        let table = Rc::clone(&self.table);
        state.on_reported(move || {
            table.change(|desk| {
                table
                    .reports
                    .try_iter()
                    .for_each(|report| desk.report(report))
            });
        });
    }
}

impl Table {
    fn change(self: &Rc<Self>, change: impl FnOnce(&mut Desk)) {
        change(&mut self.desk.borrow_mut());
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        self.paint(&ui);
        if self.desk.borrow().quits {
            // The event loop ends with its last window.
            let _ = ui.hide();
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
        self.keep_time(matches!(desk.mode, Mode::Working(_)));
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
        let update = desk.content.update.as_deref().map(texts::update_to);
        state.set_update(update.unwrap_or_default().into());
        self.stats(desk);
        self.launcher_catalog(desk);
        self.known_accounts(desk);
        let launchers = desk.content.launchers.iter().map(launcher_item).collect();
        state.set_launchers(updated(&state.get_launchers(), launchers));

        self.settings(desk);

        let Some(launcher) = desk.launcher() else {
            state.set_status(Status {
                title: texts::NO_LAUNCHER.into(),
                text: texts::NO_LAUNCHER_YET.into(),
                framed: true,
                ..Status::default()
            });
            return;
        };
        state.set_launcher(launcher.id.as_str().into());
        self.list(desk, launcher);
        self.foot(desk, launcher);
        self.display(desk, launcher);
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
        let renew = if due == 0 {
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
            Mode::Working(working) => (ui::Mode::Job, self.job(launcher, working)),
            Mode::Asking(asking) => (ui::Mode::Question, self.question(launcher, asking)),
            Mode::Editing(draft) => (ui::Mode::Edit, self.editor(launcher, draft)),
        };
        state.set_status(status);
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

    fn job(&self, launcher: &Launcher, working: &Working) -> Status {
        let state = &self.state;
        state.set_lit_before(working.lit_before as i32);
        state.set_lit(working.lit as i32);
        state.set_clock(working.seconds().into());
        state.set_waits(working.waits());
        state.set_asks_for_sign_in(launcher.kind.copies_logins() && working.waits_for_sign_in());

        let target = working.target().and_then(|id| launcher.account(id));
        let task = &working.job.task;
        let names = names(launcher, target);
        let text = match working.step {
            Some(step) => texts::step(step, task, names),
            // The second thread has not begun yet. This lasts less than one frame.
            None => String::new(),
        };
        let status = target.map_or_else(
            || Status {
                title: texts::NEW_ACCOUNT.into(),
                framed: true,
                glyph: self.glyphs.get_plus(),
                ..Status::default()
            },
            |account| self.shown(account),
        );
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
            Asking::Stopped(problem, job) => {
                let target = job.task.account().and_then(|id| launcher.account(id));
                (texts::problem(problem, names(launcher, target)), None)
            }
            Asking::BadPicture(_) => {
                let problem = raswitcher_core::error::Problem::PictureUnusable;
                (texts::problem(&problem, names(launcher, None)), None)
            }
        };
        let Question {
            sign,
            title,
            text,
            no,
            yes,
        } = question;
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
        state.set_warnings(texts::warnings(&named, settings.warn_days).into());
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

fn launcher_item(launcher: &Launcher) -> LauncherItem {
    LauncherItem {
        id: launcher.id.as_str().into(),
        name: launcher.name.as_str().into(),
        icon: logo(launcher),
        count: launcher.accounts.len() as i32,
    }
}

fn logo(launcher: &Launcher) -> Image {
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
fn updated<T: Clone + PartialEq + 'static>(old: &ModelRc<T>, rows: Vec<T>) -> ModelRc<T> {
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
