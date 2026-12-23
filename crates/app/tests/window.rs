//! Does everything in the window that a user can do, once with the mouse and once with the keyboard.

mod shared;

use std::{
    collections::BTreeSet,
    ops::ControlFlow,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions, mock_elapsed_time};
use i_slint_core::{
    accessibility::AccessibleStringProperty,
    item_tree::{ItemRc, ParentItemTraversalMode},
    items::AccessibleRole,
    lengths::logical_position_to_api,
    window::WindowInner,
};
use raswitcher::{
    demo::{self, Demo, show_problems_with_f9},
    ui::{Mode, Page, State},
    views::OnClose,
    window::{Opening, Window},
    worker::Backend,
};
use shared::{
    PLAIN,
    made_up::{Scene, World},
    real,
};
use slint::{
    ComponentHandle, LogicalSize, Model, SharedString,
    platform::{Key, PointerEventButton, WindowEvent},
};

/// What the user has in hand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hand {
    Mouse,
    Keyboard,
}
use Hand::{Keyboard, Mouse};

/// Everything that a user can press or fill in.
const CONTROLS: [AccessibleRole; 7] = [
    AccessibleRole::Button,
    AccessibleRole::Checkbox,
    AccessibleRole::Switch,
    AccessibleRole::RadioButton,
    AccessibleRole::Slider,
    AccessibleRole::TextInput,
    AccessibleRole::ListItem,
];

struct Screen {
    window: Window,
    hand: Hand,
}

/// The accounts of the mockup in a window that shows everything, and jobs that take no time.
fn open(hand: Hand) -> Screen {
    let demo = Demo::mockup().with_second(Duration::ZERO);
    open_with(demo, hand, LogicalSize::new(712.0, 1000.0))
}

fn open_with(demo: Demo, hand: Hand, size: LogicalSize) -> Screen {
    let screen = open_closed(Arc::new(demo), hand, size);
    show_problems_with_f9(&screen.window);
    screen.window.ui().show().unwrap();
    screen.settle();
    screen
}

/// The window is there, but nobody has opened it yet.
fn open_closed(backend: Arc<dyn Backend>, hand: Hand, size: LogicalSize) -> Screen {
    let options = TestingBackendOptions {
        mock_time: true,
        renderer_name: Some("software".into()),
        ..Default::default()
    };
    // The second window of a test finds the platform already there.
    let _ = slint::platform::set_platform(Box::new(TestingBackend::new(options)));
    let window = Window::new(backend).unwrap();
    window.ui().window().set_size(size);
    Screen { window, hand }
}

/// Does the same with the mouse and with the keyboard.
fn with_both(test: impl Fn(&Screen)) {
    for hand in [Mouse, Keyboard] {
        println!("with the {hand:?}");
        test(&open(hand));
    }
}

impl Screen {
    fn state(&self) -> State<'_> {
        self.window.ui().global::<State>()
    }

    /// Takes the reports of the jobs and lets the animations end.
    fn settle(&self) {
        self.state().invoke_reported();
        mock_elapsed_time(Duration::from_millis(500));
    }

    fn until(&self, reached: impl Fn(&State) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !reached(&self.state()) {
            assert!(Instant::now() < end, "still {:?}", self.title());
            thread::sleep(Duration::from_millis(1));
            self.settle();
        }
        self.settle();
    }

    fn until_idle(&self) {
        self.until(|state| state.get_mode() == Mode::Idle);
    }

    fn until_edit(&self) {
        self.until(|state| state.get_mode() == Mode::Edit);
    }

    fn until_sign_in(&self) {
        self.until(|state| state.get_waits());
    }

    fn title(&self) -> String {
        self.state().get_status().title.into()
    }

    fn text(&self) -> String {
        self.state().get_status().text.into()
    }

    fn row(&self, id: &str) -> Option<raswitcher::ui::AccountItem> {
        self.state().get_accounts().iter().find(|row| row.id == id)
    }

    fn inner(&self) -> &WindowInner {
        WindowInner::from_pub(self.window.ui().window())
    }

    fn controls(&self) -> Vec<ItemRc> {
        let mut controls = vec![];
        ItemRc::new_root(self.inner().component()).visit_descendants(|part| {
            if part.is_visible() && CONTROLS.contains(&part.accessible_role()) {
                controls.push(part.clone());
            }
            ControlFlow::<()>::Continue(())
        });
        controls
    }

    fn find(&self, name: &str) -> Option<ItemRc> {
        let mut found = self.controls();
        found.retain(|control| name_of(control).as_deref() == Some(name));
        assert!(found.len() < 2, "{name:?} is there {} times", found.len());
        found.pop()
    }

    fn click(&self, name: &str) {
        self.click_with(name, PointerEventButton::Left);
    }

    fn click_with(&self, name: &str, button: PointerEventButton) {
        // An open menu lies above everything else, and is the last one in the window.
        let control = match self.state().get_menu_open() {
            true => self
                .controls()
                .into_iter()
                .rfind(|c| name_of(c).as_deref() == Some(name)),
            false => self.find(name),
        };
        let control = control.unwrap_or_else(|| panic!("{name:?} is not in the window"));
        let middle = control.map_to_native_window(control.geometry().center());
        let position = logical_position_to_api(middle);
        let window = self.window.ui().window();
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    /// The name that a screen reader says for the part that has the keyboard.
    fn focused(&self) -> Option<String> {
        let mut item = self.inner().focus_item.borrow().upgrade();
        while let Some(part) = item {
            if let Some(name) = name_of(&part) {
                return Some(name);
            }
            item = part.parent_item(ParentItemTraversalMode::StopAtPopups);
        }
        None
    }

    fn press(&self, key: impl Into<SharedString>) {
        let text = key.into();
        let window = self.window.ui().window();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
        self.settle();
    }

    fn press_with_shift(&self, key: Key) {
        let shift = SharedString::from(Key::Shift);
        let window = self.window.ui().window();
        window.dispatch_event(WindowEvent::KeyPressed {
            text: shift.clone(),
        });
        self.press(key);
        window.dispatch_event(WindowEvent::KeyReleased { text: shift });
    }

    fn write(&self, text: &str) {
        text.chars().for_each(|letter| self.press(letter));
    }

    fn tab_to(&self, name: &str) {
        for _ in 0..60 {
            if self.focused().as_deref() == Some(name) {
                return;
            }
            self.press(Key::Tab);
        }
        panic!("Tab does not reach {name:?}");
    }

    /// Goes to a control and presses it.
    fn choose(&self, name: &str) {
        println!("{name}");
        match self.hand {
            Mouse => self.click(name),
            Keyboard => {
                self.tab_to(name);
                self.press(' ');
            }
        }
        self.settle();
    }

    /// Opens the menu of an account, which has to be selected for the keyboard.
    fn open_menu(&self, name: &str) {
        match self.hand {
            Mouse => self.click_with(name, PointerEventButton::Right),
            Keyboard => self.press_with_shift(Key::F10),
        }
        self.settle();
        assert!(self.state().get_menu_open());
    }

    /// Presses an entry of the open menu.
    fn choose_in_menu(&self, name: &str) {
        match self.hand {
            Mouse => self.click(name),
            Keyboard => {
                let count = self.state().get_menu().row_count();
                let reached = (0..count).any(|_| {
                    let there = self.focused().as_deref() == Some(name);
                    if !there {
                        self.press(Key::DownArrow);
                    }
                    there
                });
                assert!(reached, "the arrows do not reach {name:?}");
                self.press(Key::Return);
            }
        }
        self.settle();
    }

    fn menu(&self) -> Vec<String> {
        let items = self.state().get_menu();
        items.iter().map(|item| item.text.into()).collect()
    }

    /// Goes to a text field.
    fn enter(&self, name: &str) {
        match self.hand {
            Mouse => self.choose(name),
            Keyboard => self.tab_to(name),
        }
    }
}

fn name_of(part: &ItemRc) -> Option<String> {
    part.accessible_string_property(AccessibleStringProperty::Label)
        .filter(|name| !name.is_empty())
        .map(Into::into)
}

// The launchers and pages.

#[test]
fn a_launcher_and_a_page_open_from_the_sidebar() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Epic Games");
        assert_eq!(state.get_launcher(), "epic");
        assert_eq!(screen.title(), "Coyote");
        for (name, page) in [
            ("Settings", Page::Settings),
            ("Stats", Page::Stats),
            ("Add launcher", Page::Launchers),
        ] {
            screen.choose(name);
            assert_eq!(state.get_page(), page);
        }
        screen.choose("Steam");
        assert_eq!(state.get_page(), Page::Accounts);
        assert_eq!(state.get_launcher(), "steam");
    });
}

#[test]
fn the_stats_page_shows_rows_and_clear_works_by_mouse_and_keyboard() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Stats");
        assert_eq!(state.get_page(), Page::Stats);
        assert!(state.get_stats_enabled());
        assert!(state.get_stats_has_counts());
        let launchers: Vec<_> = state
            .get_stats_launchers()
            .iter()
            .map(|row| (row.name.to_string(), row.switches))
            .collect();
        assert_eq!(
            launchers,
            vec![
                ("Steam".into(), 96),
                ("Riot Games".into(), 24),
                ("Epic Games".into(), 21),
                ("Xbox".into(), 7),
                ("Microsoft Store".into(), 6),
            ]
        );
        assert_eq!(
            state.get_stats_launchers().row_data(0).unwrap().average,
            "11.8 seconds"
        );
        let accounts: Vec<_> = state
            .get_stats_accounts()
            .iter()
            .map(|row| (row.name.to_string(), row.switches))
            .collect();
        assert_eq!(
            accounts,
            vec![
                ("Grizzly".into(), 41),
                ("Jellyfish".into(), 33),
                ("Macaque".into(), 14),
                ("Nightrun".into(), 12),
                ("Coyote".into(), 11),
            ]
        );
        assert_eq!(
            state.get_stats_accounts().row_data(0).unwrap().last,
            "Signed in now"
        );
        assert_eq!(
            state.get_stats_summary(),
            "154 switches since 3 October. Counted on this PC and sent nowhere."
        );
        // Leaving the page resets the confirmation step.
        screen.choose("Clear");
        assert_eq!(state.get_stats_clear(), "Yes, clear all counts");
        assert!(state.get_stats_has_counts());
        screen.choose("Settings");
        screen.choose("Stats");
        assert_eq!(state.get_stats_clear(), "Clear");

        screen.choose("Clear");
        assert_eq!(state.get_stats_clear(), "Yes, clear all counts");
        screen.choose("Yes, clear all counts");
        assert!(!state.get_stats_has_counts());
        assert_eq!(
            state.get_stats_summary(),
            "0 switches since today. Counted on this PC and sent nowhere."
        );
        assert!(screen.find("Clear").is_none());
    });
}

#[test]
fn the_launchers_page_shows_all_launchers_and_changes_which_are_shown() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Add launcher");
        assert_eq!(state.get_page(), Page::Launchers);
        assert_eq!(state.get_found_launchers().row_count(), 10);
        assert_eq!(state.get_missing_launchers().row_count(), 19);
        assert!(state.get_can_hide_launcher());

        // Turning off the open launcher moves the selection while keeping this page open.
        assert_eq!(state.get_launcher(), "steam");
        screen.choose("Show Steam");
        assert_eq!(state.get_page(), Page::Launchers);
        assert_eq!(state.get_launcher(), "epic");
        assert_eq!(state.get_launchers().row_count(), 4);

        // Turning Steam back on keeps its saved accounts.
        screen.choose("Show Steam");
        let steam = state
            .get_launchers()
            .iter()
            .find(|item| item.id == "steam")
            .unwrap();
        assert_eq!(steam.count, 7);

        screen.choose("Show Battle.net");
        assert!(
            state
                .get_launchers()
                .iter()
                .any(|item| item.id == "BattleNet")
        );

        screen.choose("Choose program for Albion Online");
        assert_eq!(state.get_found_launchers().row_count(), 11);
        assert_eq!(state.get_missing_launchers().row_count(), 18);
        assert!(
            state
                .get_launchers()
                .iter()
                .any(|item| item.id == "Albion Online")
        );
    });
}

#[test]
fn the_last_shown_launcher_cannot_be_turned_off() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Add launcher");
        for name in [
            "Show Epic Games",
            "Show Riot Games",
            "Show Xbox",
            "Show Microsoft Store",
        ] {
            screen.choose(name);
        }
        assert_eq!(state.get_launchers().row_count(), 1);
        assert!(!state.get_can_hide_launcher());
        let steam = screen.find("Show Steam").unwrap();
        assert_eq!(
            steam
                .accessible_string_property(AccessibleStringProperty::Enabled)
                .as_deref(),
            Some("false")
        );
        if screen.hand == Mouse {
            screen.click("Show Steam");
            screen.settle();
        }
        assert_eq!(state.get_launchers().row_count(), 1);
        screen.choose("Show Epic Games");
        assert!(state.get_can_hide_launcher());
        let steam = screen.find("Show Steam").unwrap();
        assert_eq!(
            steam
                .accessible_string_property(AccessibleStringProperty::Enabled)
                .as_deref(),
            Some("true")
        );
    });
}

#[test]
fn the_store_opens_known_accounts_and_xbox_does_not() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Xbox");
        screen.choose("Add account");
        screen.until_edit();
        assert_eq!(state.get_page(), Page::Accounts);
        screen.choose("Skip");

        screen.choose("Microsoft Store");
        screen.choose("Add account");
        assert_eq!(state.get_page(), Page::Known);
        assert_eq!(state.get_known_accounts().row_count(), 3);
        assert!(state.get_known_accounts().row_data(0).unwrap().here);
        assert!(state.get_known_accounts().row_data(1).unwrap().here);
        assert!(!state.get_known_accounts().row_data(2).unwrap().here);

        screen.choose("Cancel");
        assert_eq!(state.get_page(), Page::Accounts);
        assert_eq!(state.get_accounts().row_count(), 2);

        screen.choose("Add account");
        assert_eq!(state.get_page(), Page::Known);
        screen.choose("Add lioness@example.com");
        assert_eq!(state.get_page(), Page::Accounts);
        assert_eq!(state.get_accounts().row_count(), 3);
        assert_eq!(
            screen.text(),
            "lioness@example.com was added. Windows already had its login."
        );

        screen.choose("Add account");
        assert!(state.get_known_accounts().row_data(2).unwrap().here);
        screen.choose("Sign in to another account");
        screen.until_edit();
        assert_eq!(state.get_page(), Page::Accounts);
        screen.choose("Skip");
    });
}

#[test]
fn the_import_page_toggles_selection_and_copies_accounts() {
    with_both(|screen| {
        let state = screen.state();
        screen.choose("Settings");
        screen.choose("Import");
        assert_eq!(state.get_page(), Page::Import);
        assert_eq!(state.get_import_accounts().row_count(), 6);
        assert_eq!(state.get_import_count(), 4);
        assert_eq!(state.get_import_button(), "Import 4 accounts");

        screen.choose("Copy Raccoon");
        assert_eq!(state.get_import_count(), 3);
        assert_eq!(state.get_import_button(), "Import 3 accounts");

        for name in ["Copy night owl#EUW", "Copy Grizzly", "Copy Buffalo"] {
            screen.choose(name);
        }
        assert_eq!(state.get_import_count(), 0);
        assert_eq!(state.get_import_button(), "Nothing selected");
        let disabled = screen.find("Nothing selected").unwrap();
        assert_eq!(
            disabled
                .accessible_string_property(AccessibleStringProperty::Enabled)
                .as_deref(),
            Some("false")
        );

        screen.choose("Copy Raccoon");
        assert_eq!(state.get_import_button(), "Import 1 account");
        screen.choose("Cancel");
        assert_eq!(state.get_page(), Page::Settings);

        screen.choose("Import");
        assert_eq!(state.get_import_count(), 4);
        screen.choose("Import 4 accounts");
        screen.until_idle();
        assert_eq!(state.get_page(), Page::Accounts);
        assert_eq!(state.get_launcher(), "epic");
        assert_eq!(screen.text(), "4 accounts copied from TcNo.");
        assert_eq!(state.get_accounts().row_count(), 4);

        screen.choose("Settings");
        screen.choose("Import");
        assert_eq!(state.get_import_count(), 0);
        assert_eq!(state.get_import_button(), "Nothing selected");
    });
}

#[test]
fn the_stats_page_explains_when_usage_stats_are_off_and_still_clears() {
    with_both(|screen| {
        screen.choose("Settings");
        screen.choose("Keep usage stats");
        screen.choose("Stats");
        assert!(!screen.state().get_stats_enabled());
        assert!(screen.state().get_stats_has_counts());
        assert_eq!(screen.state().get_page(), Page::Stats);
        screen.choose("Clear");
        screen.choose("Yes, clear all counts");
        assert!(!screen.state().get_stats_has_counts());
    });
}

#[test]
fn the_buttons_of_the_title_bar_work() {
    with_both(|screen| {
        let window = screen.window.ui().window();
        screen.choose("Maximize");
        assert!(window.is_maximized());
        screen.choose("Restore");
        assert!(!window.is_maximized());
        screen.choose("Minimize");
        assert!(window.is_minimized());
        window.set_minimized(false);
        screen.choose("Close");
        assert!(!window.is_visible());
    });
}

#[test]
fn the_update_button_installs_the_new_version() {
    with_both(|screen| {
        screen.choose("Settings");
        screen.choose("Update to 1.1.0");
        assert_eq!(screen.state().get_page(), Page::Accounts);
        screen.until_idle();
        assert_eq!(screen.text(), "RASwitcher is now version 1.1.0.");
        assert_eq!(screen.state().get_update(), "");
    });
}

#[test]
fn the_display_names_the_new_version_and_the_step() {
    let slow = Demo::mockup().with_second(Duration::from_millis(200));
    let screen = open_with(slow, Mouse, LogicalSize::new(712.0, 1000.0));
    screen.choose("Update to 1.1.0");
    screen.until(|state| !state.get_status().text.is_empty());
    assert_eq!(screen.title(), "Version 1.1.0");
    assert_eq!(screen.state().get_switch(), "Updating");
    assert!(!screen.state().get_waits());
    let installs = "Installing. RASwitcher opens again by itself";
    screen.until(|state| state.get_status().text == installs);
}

// Finding and selecting.

#[test]
fn the_search_keeps_what_fits() {
    with_both(|screen| {
        screen.enter("Find an account");
        screen.write("garage");
        assert_eq!(screen.state().get_accounts().row_count(), 1);
        screen.write("?");
        assert_eq!(screen.state().get_accounts().row_count(), 0);
        assert!(screen.state().get_nothing().contains("garage?"));
        (0..7).for_each(|_| screen.press(Key::Backspace));
        assert_eq!(screen.state().get_accounts().row_count(), 7);
    });
}

#[test]
fn an_account_is_selected_and_then_signed_in() {
    let screen = open(Mouse);
    screen.choose("tiger.exe");
    assert_eq!(screen.state().get_picked(), "tiger");
    screen.choose("Switch to tiger.exe");
    screen.until_idle();
    assert_eq!(screen.title(), "tiger.exe");

    let screen = open(Keyboard);
    (0..2).for_each(|_| screen.press(Key::DownArrow));
    assert_eq!(screen.state().get_picked(), "tiger");
    assert_eq!(screen.focused().as_deref(), Some("tiger.exe"));
    screen.press(Key::UpArrow);
    screen.press(Key::DownArrow);
    screen.press(Key::Return);
    screen.until_idle();
    assert_eq!(screen.title(), "tiger.exe");
}

#[test]
fn the_search_selects_what_it_shows() {
    with_both(|screen| {
        let button = || String::from(screen.state().get_switch());
        screen.enter("Find an account");
        screen.write("garage");
        assert_eq!(button(), "Switch to Garage sale");
        screen.write("?");
        assert_eq!(button(), "");
        for key in [Key::Return, Key::F2] {
            screen.press(key);
            assert_eq!(screen.state().get_mode(), Mode::Idle);
        }
        screen.press(Key::Backspace);
        match screen.hand {
            Mouse => screen.choose("Switch to Garage sale"),
            Keyboard => screen.press(Key::Return),
        }
        screen.until_idle();
        assert_eq!(screen.title(), "Garage sale");
    });
}

#[test]
fn a_double_click_switches() {
    let screen = open(Mouse);
    screen.choose("Nightrun");
    screen.settle();
    (0..2).for_each(|_| screen.click("Nightrun"));
    screen.until_idle();
    assert_eq!(screen.title(), "Nightrun");
}

// The jobs.

#[test]
fn an_added_account_can_get_a_label_at_once() {
    with_both(|screen| {
        screen.choose("Add account");
        screen.until_edit();
        assert_eq!(screen.focused().as_deref(), Some("Label"));
        screen.write("Second home");
        screen.choose("Save");
        assert_eq!(screen.title(), "Second home");

        screen.choose("Add account");
        screen.until_edit();
        screen.choose("Skip");
        assert_eq!(screen.title(), "Night owl");
    });
}

#[test]
fn a_sign_in_goes_on_or_is_cancelled() {
    with_both(|screen| {
        screen.choose("Riot Games");
        screen.choose("Add account");
        screen.until_sign_in();
        screen.choose("Cancel");
        screen.until_idle();
        assert_eq!(screen.state().get_accounts().row_count(), 3);

        screen.choose("Add account");
        screen.until_sign_in();
        screen.choose("I'm signed in");
        screen.until_edit();
        assert_eq!(screen.state().get_accounts().row_count(), 4);
    });
}

#[test]
fn all_due_logins_are_renewed() {
    with_both(|screen| {
        let due = String::from(screen.state().get_renew());
        screen.choose(&due);
        screen.until_idle();
        assert_eq!(screen.state().get_renew(), "");
        assert_eq!(screen.title(), "Grizzly");
    });
}

// The editor.

/// Opens the editor for the garage account.
fn edit_garage(screen: &Screen) {
    match screen.hand {
        Mouse => {
            screen.choose("Garage sale");
            screen.choose("Change the label and picture of Garage sale");
        }
        Keyboard => {
            (0..3).for_each(|_| screen.press(Key::DownArrow));
            screen.press(Key::F2);
        }
    }
    assert_eq!(screen.state().get_label(), "Garage sale");
    assert_eq!(screen.focused().as_deref(), Some("Label"));
}

#[test]
fn a_label_is_changed() {
    with_both(|screen| {
        edit_garage(screen);
        screen.write("Old cars");
        match screen.hand {
            Mouse => screen.choose("Save"),
            Keyboard => screen.press(Key::Return),
        }
        assert_eq!(screen.row("garage").unwrap().name, "Old cars");
        assert_eq!(screen.focused().as_deref(), Some("Old cars"));
    });
}

#[test]
fn cancel_and_esc_forget_the_label() {
    with_both(|screen| {
        edit_garage(screen);
        screen.write("Old cars");
        match screen.hand {
            Mouse => screen.choose("Cancel"),
            Keyboard => screen.press(Key::Escape),
        }
        assert_eq!(screen.state().get_mode(), Mode::Idle);
        assert_eq!(screen.row("garage").unwrap().name, "Garage sale");
    });
}

#[test]
fn the_pen_is_reached_by_keyboard() {
    let screen = open(Keyboard);
    screen.tab_to("Jellyfish");
    screen.choose("Change the label and picture of Jellyfish");
    assert_eq!(screen.state().get_mode(), Mode::Edit);
}

#[test]
fn an_own_picture_comes_and_goes() {
    with_both(|screen| {
        edit_garage(screen);
        assert_eq!(screen.state().get_own_picture(), "");
        screen.choose("Change picture");
        let back = String::from(screen.state().get_own_picture());
        assert!(!back.is_empty());
        screen.choose(&back);
        assert_eq!(screen.state().get_own_picture(), "");
    });
}

#[test]
fn an_account_is_removed_only_after_the_question() {
    with_both(|screen| {
        edit_garage(screen);
        screen.choose("Remove account");
        assert_eq!(screen.title(), "Remove Garage sale?");
        assert_eq!(screen.focused().as_deref(), Some("Keep it"));
        screen.choose("Keep it");
        assert!(screen.row("garage").is_some());

        edit_garage_again(screen);
        screen.choose("Remove account");
        screen.choose("Remove");
        screen.until_idle();
        assert!(screen.row("garage").is_none());
    });
}

/// The account is still selected.
fn edit_garage_again(screen: &Screen) {
    match screen.hand {
        Mouse => screen.choose("Change the label and picture of Garage sale"),
        Keyboard => screen.press(Key::F2),
    }
}

#[test]
fn a_question_ends_with_esc() {
    let screen = open(Keyboard);
    screen.press(Key::F9);
    assert_eq!(screen.state().get_mode(), Mode::Question);
    screen.press(Key::Escape);
    assert_eq!(screen.state().get_mode(), Mode::Idle);
}

#[test]
fn every_problem_can_be_answered_with_each_button() {
    let screen = open(Keyboard);
    for problem in demo::problems() {
        for answer in [State::get_no, State::get_yes] {
            screen.press(Key::F9);
            let name = String::from(answer(&screen.state()));
            if !name.is_empty() {
                screen.choose(&name);
                assert_ne!(screen.state().get_mode(), Mode::Question, "{problem:?}");
                screen.until(|state| state.get_mode() != Mode::Job);
            }
            screen.press(Key::Escape);
            screen.press_with_shift(Key::F9);
        }
        screen.press(Key::F9);
    }
}

// The settings.

#[test]
fn every_setting_can_be_changed() {
    with_both(|screen| {
        screen.choose("Settings");
        let before = screen.state().get_settings();
        for name in [
            "Warn me before a login ends",
            "While you're away",
            "Quit completely",
            "Start with Windows",
            "Keep usage stats",
        ] {
            screen.choose(name);
        }
        let after = screen.state().get_settings();
        assert_ne!(before.warn, after.warn);
        assert_ne!(before.start_with_windows, after.start_with_windows);
        assert_ne!(before.stats, after.stats);
        assert!(after.renew_away && after.quit_on_close);
        screen.choose("Off");
        screen.choose("Keep the icon");
        let after = screen.state().get_settings();
        assert!(!after.renew_away && !after.quit_on_close);
    });
}

/// The warning is off for a new user, and the list still has to show which logins end soon.
#[test]
fn without_the_warning_the_list_looks_the_same() {
    let screen = open(Mouse);
    let list = || {
        let rows = screen.state().get_accounts();
        let levels: Vec<_> = rows.iter().map(|row| (row.days, row.level)).collect();
        (levels, screen.state().get_renew())
    };
    let before = list();
    assert_ne!(before.1, "");
    screen.choose("Settings");
    assert!(screen.state().get_settings().warn);
    screen.choose("Warn me before a login ends");
    assert!(!screen.state().get_settings().warn);
    screen.choose("Steam");
    assert_eq!(list(), before);
}

#[test]
fn the_warning_moves() {
    with_both(|screen| {
        screen.choose("Settings");
        match screen.hand {
            // The middle of the line, which goes from 0 to 60.
            Mouse => screen.choose("How early to warn"),
            Keyboard => {
                screen.tab_to("How early to warn");
                screen.press(Key::End);
                (0..6).for_each(|_| screen.press(Key::LeftArrow));
            }
        }
        assert_eq!(screen.state().get_settings().warn_days, 30);
    });
}

// The menu of an account.

#[test]
fn the_menu_starts_a_steam_account_as_the_user_wants() {
    for (entry, text) in [
        ("Switch to Jellyfish", "Signed in to Steam in"),
        ("Online", "Signed in to Steam in"),
        ("Away", "Signed in to Steam in"),
        ("Invisible", "Signed in to Steam in"),
        (
            "Switch in offline mode",
            "Steam starts in offline mode with this account.",
        ),
    ] {
        with_both(|screen| {
            screen.open_menu("Jellyfish");
            screen.choose_in_menu(entry);
            assert!(!screen.state().get_menu_open());
            screen.until_idle();
            assert_eq!(screen.title(), "Jellyfish");
            assert!(screen.text().starts_with(text), "{}", screen.text());
        });
    }
}

#[test]
fn a_game_is_found_and_started_from_the_menu() {
    with_both(|screen| {
        screen.open_menu("Jellyfish");
        screen.choose_in_menu("Switch and start a game");
        screen.until(|state| state.get_menu().row_count() > 20);
        // Typing works in both ways, and a blank belongs to the name.
        screen.write("portal 2");
        assert_eq!(screen.focused().as_deref(), Some("Portal 2"));
        (0..4).for_each(|_| screen.settle());
        screen.press("t");
        assert_eq!(screen.focused().as_deref(), Some("Team Fortress 2"));
        screen.press(Key::End);
        assert_eq!(screen.focused().as_deref(), Some("Undertale"));

        // Escape goes back to the menu, and then out of it.
        screen.press(Key::Escape);
        assert_eq!(screen.menu()[0], "Switch to Jellyfish");
        assert_eq!(screen.focused().as_deref(), Some("Switch and start a game"));
        screen.press(Key::Return);
        screen.until(|state| state.get_menu().row_count() > 20);
        screen.choose_in_menu("Among Us");
        screen.until_idle();
        assert!(screen.text().ends_with("seconds. The game starts now."));
    });
}

#[test]
fn the_menu_closes_without_a_choice() {
    with_both(|screen| {
        screen.open_menu("Jellyfish");
        match screen.hand {
            // Somewhere else in the window.
            Mouse => {
                let position = slint::LogicalPosition::new(20.0, 600.0);
                let button = PointerEventButton::Left;
                let window = screen.window.ui().window();
                window.dispatch_event(WindowEvent::PointerPressed { position, button });
                window.dispatch_event(WindowEvent::PointerReleased { position, button });
                screen.settle();
            }
            Keyboard => screen.press(Key::Escape),
        }
        assert!(!screen.state().get_menu_open());
        assert_eq!(screen.focused().as_deref(), Some("Jellyfish"));
        assert_eq!(screen.state().get_mode(), Mode::Idle);
        // The arrows belong to the list again.
        screen.press(Key::DownArrow);
        assert_ne!(screen.focused().as_deref(), Some("Jellyfish"));
    });
}

#[test]
fn the_menu_changes_copies_and_removes() {
    with_both(|screen| {
        screen.open_menu("Jellyfish");
        screen.choose_in_menu("Copy profile link");
        assert_eq!(screen.text(), "The profile link of Jellyfish was copied");
        let platform = screen.inner().context().platform();
        let clipboard = i_slint_core::platform::Clipboard::DefaultClipboard;
        let copied = platform.clipboard_text(clipboard);
        assert_eq!(
            copied.as_deref(),
            Some("https://steamcommunity.com/profiles/jelly")
        );
        screen.open_menu("Jellyfish");
        screen.choose_in_menu("Change name or picture");
        assert_eq!(screen.state().get_mode(), Mode::Edit);
        screen.press(Key::Escape);
        screen.open_menu("Jellyfish");
        screen.choose_in_menu("Remove account");
        assert_eq!(screen.state().get_mode(), Mode::Question);
        screen.choose("Remove");
        screen.until_idle();
        assert!(screen.row("jelly").is_none());
    });
}

#[test]
fn the_keys_in_the_menu_work_while_it_is_open() {
    with_both(|screen| {
        screen.open_menu("Jellyfish");
        screen.press(Key::F2);
        assert_eq!(screen.state().get_mode(), Mode::Edit);
        assert!(!screen.state().get_menu_open());
        screen.press(Key::Escape);
        screen.open_menu("Jellyfish");
        screen.press(Key::Return);
        screen.until_idle();
        assert_eq!(screen.title(), "Jellyfish");
        // The account in use has no switch.
        screen.click_with("Jellyfish", PointerEventButton::Right);
        screen.settle();
        screen.press(Key::Return);
        assert!(screen.state().get_menu_open());
    });
}

#[test]
fn the_menu_offers_only_what_fits_the_account() {
    let screen = open(Mouse);
    screen.click_with("Grizzly", PointerEventButton::Right);
    screen.settle();
    let of_active = [
        "Copy profile link",
        "Copy Steam ID",
        "Change name or picture",
    ];
    assert_eq!(screen.menu(), of_active);
    // A page or a job closes it.
    screen.state().invoke_open_page(Page::Settings);
    screen.settle();
    assert!(!screen.state().get_menu_open());

    screen.choose("Epic Games");
    let other = screen.state().get_accounts();
    let other = other.iter().find(|row| !row.active).unwrap();
    screen.click_with(&other.name, PointerEventButton::Right);
    screen.settle();
    let switch = format!("Switch to {}", other.name);
    let of_epic = [&*switch, "Change name or picture", "Remove account"];
    assert_eq!(screen.menu(), of_epic);
    screen.state().invoke_switch_to(other.id);
    screen.settle();
    assert!(!screen.state().get_menu_open());
}

#[test]
fn the_menu_stays_in_the_smallest_window() {
    let demo = Demo::accounts().with_second(Duration::ZERO);
    let screen = open_with(demo, Mouse, LogicalSize::new(680.0, 480.0));
    let last = screen.state().get_accounts().row_data(3).unwrap();
    screen.click_with(&last.name, PointerEventButton::Right);
    screen.settle();
    for games in [false, true] {
        if games {
            screen.choose_in_menu("Switch and start a game");
            screen.until(|state| state.get_menu().row_count() > 20);
        }
        screen.press(Key::End);
        let entry = screen.focused().unwrap();
        let entry = screen.find(&entry).unwrap();
        let corner = entry.map_to_native_window(entry.geometry().max());
        assert!(corner.x < 680.0 && corner.y < 480.0, "{corner:?}");
    }
}

// What holds for all of it.

/// Brings the window into each of its states.
fn states() -> Vec<(&'static str, Screen)> {
    let in_state = |name, prepare: fn(&Screen)| {
        let screen = open(Mouse);
        prepare(&screen);
        (name, screen)
    };
    vec![
        in_state("quiet", |_| {}),
        in_state("editor", edit_garage),
        in_state("own picture", |screen| {
            edit_garage(screen);
            screen.choose("Change picture");
        }),
        in_state("question", |screen| {
            edit_garage(screen);
            screen.choose("Remove account");
        }),
        in_state("sign-in", |screen| {
            screen.choose("Riot Games");
            screen.choose("Add account");
            screen.until_sign_in();
        }),
        in_state("settings", |screen| screen.choose("Settings")),
        in_state("stats", |screen| screen.choose("Stats")),
        in_state("launchers", |screen| screen.choose("Add launcher")),
        in_state("known", |screen| {
            screen.choose("Microsoft Store");
            screen.choose("Add account");
        }),
        in_state("import", |screen| {
            screen.choose("Settings");
            screen.choose("Import");
        }),
        in_state("stats confirm", |screen| {
            screen.choose("Stats");
            screen.choose("Clear");
        }),
        in_state("stats off", |screen| {
            screen.choose("Settings");
            screen.choose("Keep usage stats");
            screen.choose("Stats");
        }),
        in_state("stats empty", |screen| {
            screen.choose("Stats");
            screen.choose("Clear");
            screen.choose("Yes, clear all counts");
        }),
        in_state("nothing found", |screen| {
            screen.enter("Find an account");
            screen.write("nobody");
        }),
    ]
}

#[test]
fn every_control_has_a_name_and_the_keyboard_reaches_it() {
    for (state, screen) in states() {
        let is_enabled = |control: &ItemRc| {
            control
                .accessible_string_property(AccessibleStringProperty::Enabled)
                .is_none_or(|enabled| enabled == "true")
        };
        let mut names = BTreeSet::new();
        for control in screen.controls() {
            let name = name_of(&control);
            let name = name.unwrap_or_else(|| panic!("{state}: {:?}", control.accessible_role()));
            // The arrow keys go to the other rows, and their pens follow.
            let in_row = control.accessible_role() == AccessibleRole::ListItem
                || name.starts_with("Change the label and picture of");
            if is_enabled(&control) && !in_row {
                assert!(names.insert(name.clone()), "{state}: two are named {name}");
            }
        }
        for _ in 0..60 {
            screen.press(Key::Tab);
            let name = screen.focused();
            names.remove(&name.unwrap_or_else(|| panic!("{state}: a stop has no name")));
        }
        assert!(names.is_empty(), "{state}: Tab does not reach {names:?}");
    }
}

#[test]
fn a_screen_reader_can_press_every_button_and_reads_whole_sentences() {
    for (state, screen) in states() {
        ItemRc::new_root(screen.inner().component()).visit_descendants(|part| {
            let text = |what| part.accessible_string_property(what).unwrap_or_default();
            if part.accessible_role() == AccessibleRole::Button {
                // With this, Windows offers no action for a button.
                let selectable = text(AccessibleStringProperty::ItemSelectable);
                assert_ne!(selectable, "true", "{state}: {:?}", name_of(part));
            }
            for what in [
                AccessibleStringProperty::Label,
                AccessibleStringProperty::Description,
            ] {
                let text = text(what);
                let bad = ["..", ". .", "?.", ".,"]
                    .iter()
                    .any(|bad| text.contains(bad));
                assert!(!bad, "{state}: {text}");
            }
            ControlFlow::<()>::Continue(())
        });
    }
}

#[test]
fn the_smallest_window_scrolls_to_the_part_with_the_keyboard() {
    let demo = Demo::accounts().with_second(Duration::ZERO);
    let screen = open_with(demo, Keyboard, LogicalSize::new(680.0, 480.0));
    // The first step up from the signed-in account goes to the last one.
    screen.press(Key::UpArrow);
    assert_eq!(screen.focused().as_deref(), Some("Quiet one"));
    assert!(screen.find("Quiet one").is_some(), "it is out of sight");
    screen.choose("Settings");
    assert!(screen.find("Keep usage stats").is_none());
    screen.tab_to("Keep usage stats");
    assert!(
        screen.find("Keep usage stats").is_some(),
        "it is out of sight"
    );
    screen.choose("Add launcher");
    assert!(screen.find("Choose program for WhatsApp").is_none());
    screen.tab_to("Choose program for WhatsApp");
    assert!(
        screen.find("Choose program for WhatsApp").is_some(),
        "it is out of sight"
    );
}

#[test]
fn a_quiet_window_does_nothing() {
    let screen = open(Mouse);
    let rests = || {
        let timer = slint::platform::duration_until_next_timer_update();
        let window = screen.window.ui().window();
        timer.is_none() && !window.has_active_animations()
    };
    assert!(rests());
    screen.choose("Riot Games");
    screen.choose("Add account");
    screen.until_sign_in();
    assert!(!rests(), "the seconds of a job run");
    screen.choose("Cancel");
    screen.until_idle();
    assert!(rests());
}

#[test]
fn two_paints_without_a_change_keep_every_icon_equal() {
    let screen = open(Mouse);
    let state = screen.state();
    let sidebar_before: Vec<_> = state.get_launchers().iter().map(|i| i.icon).collect();
    let found_before: Vec<_> = state.get_found_launchers().iter().map(|i| i.icon).collect();
    let missing_before: Vec<_> = state
        .get_missing_launchers()
        .iter()
        .map(|i| i.icon)
        .collect();
    let stats_l_before: Vec<_> = state.get_stats_launchers().iter().map(|i| i.icon).collect();
    let stats_a_before: Vec<_> = state.get_stats_accounts().iter().map(|i| i.icon).collect();

    // Steam is first in all four lists; cached SVG handles compare equal across lists too.
    assert_eq!(sidebar_before[0], found_before[0]);
    assert_eq!(sidebar_before[0], stats_l_before[0]);
    assert_eq!(sidebar_before[0], stats_a_before[0]);

    screen.window.paint();

    let sidebar_after: Vec<_> = state.get_launchers().iter().map(|i| i.icon).collect();
    let found_after: Vec<_> = state.get_found_launchers().iter().map(|i| i.icon).collect();
    let missing_after: Vec<_> = state
        .get_missing_launchers()
        .iter()
        .map(|i| i.icon)
        .collect();
    let stats_l_after: Vec<_> = state.get_stats_launchers().iter().map(|i| i.icon).collect();
    let stats_a_after: Vec<_> = state.get_stats_accounts().iter().map(|i| i.icon).collect();

    assert_eq!(sidebar_before, sidebar_after);
    assert_eq!(found_before, found_after);
    assert_eq!(missing_before, missing_after);
    assert_eq!(stats_l_before, stats_l_after);
    assert_eq!(stats_a_before, stats_a_after);
}

// The same window with the real backend and a made-up launcher.

fn open_real(hand: Hand) -> (World, Screen) {
    let world = World::new(PLAIN);
    world.scene.open_launcher();
    let backend = Arc::new(real(&world.scene));
    let screen = open_closed(backend, hand, LogicalSize::new(712.0, 1000.0));
    screen.window.begin(Opening::Window).unwrap();
    screen.settle();
    (world, screen)
}

fn add(screen: &Screen, scene: &Scene, user: &str) {
    screen.choose("Add account");
    screen.until_sign_in();
    scene.pc.pass(Duration::from_secs(1));
    scene.sign_in(user);
    screen.choose("I'm signed in");
    screen.until_edit();
}

#[test]
fn real_accounts_are_added_switched_and_removed() {
    for hand in [Mouse, Keyboard] {
        let (world, screen) = open_real(hand);
        let scene = &world.scene;
        assert_eq!(screen.title(), "No account yet");
        add(&screen, scene, "coyote");
        screen.write("Main one");
        screen.choose("Save");
        add(&screen, scene, "grizzly");
        screen.choose("Skip");
        assert_eq!(screen.title(), "Name of grizzly");

        screen.press(Key::DownArrow);
        screen.choose("Switch to Main one");
        screen.until_idle();
        assert_eq!(screen.title(), "Main one", "{}", screen.text());
        assert_eq!(scene.state(), "coyote");

        screen.press(Key::DownArrow);
        screen.press(Key::F2);
        screen.choose("Remove account");
        screen.choose("Remove");
        screen.until_idle();
        assert_eq!(screen.state().get_accounts().row_count(), 1);
        assert_eq!(scene.state(), "coyote");
    }
}

#[test]
fn the_window_leaves_the_icon_or_ends_the_app() {
    for on_close in [OnClose::Icon, OnClose::Quit] {
        let (world, screen) = open_real(Mouse);
        if on_close == OnClose::Quit {
            screen.choose("Settings");
            screen.choose("Quit completely");
        }
        screen.choose("Close");
        assert!(!screen.window.ui().window().is_visible());
        assert_eq!(screen.window.is_over(), on_close == OnClose::Quit);
        drop(screen);
        // The next start opens at the same place.
        let (id, place) = real(&world.scene).opened_last();
        assert!(id.is_some());
        assert_eq!(place.unwrap().height, 1000);
    }
}

#[test]
fn failing_backend_shows_errors_in_list_pages_and_footer() {
    use raswitcher::{
        pictures::Picture,
        texts,
        views::{Content, Settings},
        worker::{Address, Backend, Done, Job, KnownAccount, Stopped, Talk, TcnoList},
    };
    use raswitcher_core::error::{Problem, Result};

    struct Failing(Demo);
    impl Backend for Failing {
        fn clock(&self) -> &dyn raswitcher_core::os::Clock {
            self.0.clock()
        }
        fn content(&self) -> Content {
            self.0.content()
        }
        fn relabel(&self, a: &Address, l: Option<String>, p: Option<Picture>) -> Result<()> {
            self.0.relabel(a, l, p)
        }
        fn save_settings(&self, s: Settings) -> Result<()> {
            self.0.save_settings(s)
        }
        fn clear_stats(&self) -> Result<()> {
            self.0.clear_stats()
        }
        fn show_launcher(&self, _: &str, _: bool) -> Result<()> {
            Err(Problem::AccountListUnreadable.into())
        }
        fn choose_launcher_program(&self, _: &str) -> Result<bool> {
            Err(Problem::AccountListUnreadable.into())
        }
        fn known_microsoft_accounts(&self) -> Result<Vec<KnownAccount>> {
            Err(Problem::AccountListUnreadable.into())
        }
        fn add_microsoft_account(&self, _: &str) -> Result<String> {
            Err(Problem::AccountListUnreadable.into())
        }
        fn tcno_accounts(&self) -> Result<TcnoList> {
            Err(Problem::TcnoEncrypted.into())
        }
        fn choose_tcno_folder(&self) -> Result<bool> {
            Err(Problem::TcnoNotFound.into())
        }
        fn choose_picture(&self) -> Option<Vec<u8>> {
            None
        }
        fn run(&self, j: &Job, t: &Talk) -> Result<Done, Stopped> {
            self.0.run(j, t)
        }
    }

    let options = TestingBackendOptions {
        mock_time: true,
        renderer_name: Some("software".into()),
        ..Default::default()
    };
    let _ = slint::platform::set_platform(Box::new(TestingBackend::new(options)));
    let window = Window::new(Arc::new(Failing(Demo::mockup()))).unwrap();
    window
        .ui()
        .window()
        .set_size(LogicalSize::new(712.0, 1000.0));
    window.ui().show().unwrap();
    let screen = Screen {
        window,
        hand: Mouse,
    };
    screen.settle();
    let state = screen.state();

    screen.choose("Add launcher");
    screen.choose("Show Epic Games");
    assert_eq!(state.get_page_note(), texts::NOT_SAVED);

    screen.choose("Microsoft Store");
    assert_eq!(state.get_page_note(), "");
    screen.choose("Add account");
    assert_eq!(state.get_page(), Page::Known);
    assert_eq!(state.get_known_error(), texts::KNOWN_NOT_READ);

    screen.choose("Settings");
    screen.choose("Import");
    assert_eq!(state.get_page(), Page::Import);
    assert_eq!(
        state.get_import_error(),
        "TcNo has encrypted its accounts. Turn this off in TcNo, then import again."
    );
    assert!(screen.find("Choose folder").is_none());
    for _ in 0..2 {
        state.invoke_choose_tcno_folder();
        screen.settle();
        assert_eq!(
            state.get_import_error(),
            "TcNo was not found. Choose its folder."
        );
        // Only then the page has a button for it.
        screen.choose("Choose folder");
    }
}
