//! Connects the window to the accounts.

use std::{cell::RefCell, rc::Rc};

use slint::{ComponentHandle, Image, Model, ModelRc, PlatformError, SharedString, VecModel};

use crate::{
    pictures::Place,
    texts,
    ui::{AccountItem, App, LauncherItem, Level, Page, State, Status},
    views::{Account, Content, Kind, Launcher, Life, Moment},
};

/// Accounts with at most this many days left get a warning.
const WARN_DAYS: i64 = 20;

/// The open window. It closes when this is dropped.
pub struct Window {
    ui: App,
    desk: Rc<RefCell<Desk>>,
}

/// What the window shows at the moment.
struct Desk {
    content: Content,
    /// Place of the open launcher.
    open: usize,
    picked: Option<String>,
    query: String,
    page: Page,
}

impl Window {
    pub fn new(content: Content) -> Result<Self, PlatformError> {
        let ui = App::new()?;
        let desk = Desk {
            picked: content.launchers.first().and_then(Launcher::first_choice),
            content,
            open: 0,
            query: String::new(),
            page: Page::Accounts,
        };
        let window = Self {
            ui,
            desk: Rc::new(RefCell::new(desk)),
        };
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
        // Only now is the scale of the screen known.
        self.paint();
        slint::run_event_loop()
    }

    /// Writes everything that has changed into the window.
    pub fn paint(&self) {
        self.desk.borrow().paint(&self.ui);
    }

    fn connect(&self) {
        let state = self.ui.global::<State>();
        state.on_open_launcher(self.with(|desk, id: SharedString| desk.open_launcher(&id)));
        state.on_open_page(self.with(|desk, page| desk.page = page));
        state.on_pick(self.with(|desk, id: SharedString| desk.pick(&id)));
        state.on_search(self.with(|desk, query: SharedString| {
            desk.query = query.into();
            desk.page = Page::Accounts;
        }));
    }

    /// Makes a callback that changes the desk and then paints the window.
    fn with<T: 'static>(&self, change: impl Fn(&mut Desk, T) + 'static) -> impl Fn(T) + 'static {
        let (ui, desk) = (self.ui.as_weak(), Rc::clone(&self.desk));
        move |value| {
            change(&mut desk.borrow_mut(), value);
            if let Some(ui) = ui.upgrade() {
                desk.borrow().paint(&ui);
            }
        }
    }
}

impl Desk {
    fn launcher(&self) -> Option<&Launcher> {
        self.content.launchers.get(self.open)
    }

    fn open_launcher(&mut self, id: &str) {
        let Some(place) = self
            .content
            .launchers
            .iter()
            .position(|launcher| launcher.id == id)
        else {
            return;
        };
        self.open = place;
        self.page = Page::Accounts;
        self.query.clear();
        self.picked = self.content.launchers[place].first_choice();
    }

    /// A click on the signed-in account selects nothing, because there is nothing to switch.
    fn pick(&mut self, id: &str) {
        let active = self
            .launcher()
            .is_some_and(|l| l.signed_in.as_deref() == Some(id));
        self.picked = (!active).then(|| id.into());
    }

    fn paint(&self, ui: &App) {
        let state = ui.global::<State>();
        let scale = ui.window().scale_factor();
        let now = Moment::now();
        state.set_page(self.page);
        if state.get_query() != self.query {
            state.set_query(self.query.as_str().into());
        }
        let update = self.content.update.as_deref().map(texts::update_to);
        state.set_update(update.unwrap_or_default().into());
        let launchers = self.content.launchers.iter().map(launcher_item).collect();
        state.set_launchers(updated(&state.get_launchers(), launchers));

        let Some(launcher) = self.launcher() else {
            state.set_status(Status {
                title: texts::NO_LAUNCHER.into(),
                text: texts::NO_LAUNCHER_YET.into(),
                nobody: true,
                ..Status::default()
            });
            return;
        };
        state.set_launcher(launcher.id.as_str().into());
        let found = launcher.found(&self.query);
        let rows = found
            .iter()
            .map(|a| account_item(launcher, a, now, scale))
            .collect();
        state.set_accounts(updated(&state.get_accounts(), rows));
        state.set_nothing(
            texts::empty_list(&launcher.name, &self.query, !launcher.accounts.is_empty()).into(),
        );
        state.set_has_dates(launcher.kind == Kind::Steam);
        state.set_status(status(launcher, now, scale));

        let due = launcher.renewable(now).len();
        state.set_renew(if due == 0 {
            "".into()
        } else {
            texts::renew(due).into()
        });
        let picked = self.picked.as_deref().and_then(|id| launcher.account(id));
        state.set_picked(picked.map(|a| a.id.as_str()).unwrap_or_default().into());
        let switch = picked.map(|a| texts::switch_to(a.shown_name(), launcher.life(a, now)));
        state.set_switch(switch.unwrap_or_default().into());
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
    Image::load_from_svg_data(launcher.icon).unwrap_or_default()
}

fn account_item(launcher: &Launcher, account: &Account, now: Moment, scale: f32) -> AccountItem {
    let life = launcher.life(account, now);
    let (picture, letter) = portrait(account, Place::Row, scale);
    AccountItem {
        id: account.id.as_str().into(),
        name: account.shown_name().into(),
        detail: account.detail().into(),
        used: texts::used(account.last_used, now).into(),
        days: texts::days(life).into(),
        left: life.part_left(),
        level: level(life),
        active: launcher.is_active(account),
        picture,
        letter,
    }
}

fn status(launcher: &Launcher, now: Moment, scale: f32) -> Status {
    let Some(account) = launcher.active() else {
        return Status {
            title: texts::NO_ACCOUNT.into(),
            text: texts::no_account(&launcher.name).into(),
            nobody: true,
            icon: logo(launcher),
            ..Status::default()
        };
    };
    let life = launcher.life(account, now);
    let (picture, letter) = portrait(account, Place::Display, scale);
    let (number, unit) = match life {
        Life::Days(1) => ("1".into(), "day left on this login".into()),
        Life::Days(days) => (days.to_string(), "days left on this login".into()),
        _ => (String::new(), String::new()),
    };
    Status {
        title: account.shown_name().into(),
        text: texts::signed_in_to(&launcher.name).into(),
        picture,
        letter,
        number: number.into(),
        unit: SharedString::from(unit),
        level: level(life),
        ..Status::default()
    }
}

/// The picture, or the letter in its place.
fn portrait(account: &Account, place: Place, scale: f32) -> (Image, SharedString) {
    match account.shown_picture() {
        Some(picture) => (picture.draw(place, scale), SharedString::new()),
        None => (Image::default(), account.letter().into()),
    }
}

fn level(life: Life) -> Level {
    match life {
        Life::None => Level::None,
        Life::Unknown => Level::Unknown,
        Life::Ended => Level::Ended,
        Life::Days(days) if !Life::Days(days).renewable() => Level::Fine,
        Life::Days(days) if days <= WARN_DAYS => Level::Urgent,
        Life::Days(_) => Level::Soon,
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
