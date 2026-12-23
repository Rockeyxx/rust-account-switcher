//! Draws the window into a picture, without a screen:
//! `cargo run --example picture --features demo -- window.png 2`
//!
//! Actions can follow: `mockup` takes the accounts of the mockup instead of the 30 of the demo,
//! `size:680x480` sets the size, and `accounts:1` leaves only so many of the first launcher.
//! `launcher:epic`, `pick:night`, `edit:garage`, `type:Main`, `search:pug`, `page:settings`,
//! `scroll:200` and `warn:off` do what the user does. `problem:0` shows the first problem of the
//! design's table, and `wait:1.2` lets the jobs run for so many seconds. `menu:jelly` opens the menu of
//! an account, `games` its list of games, and `keys:` presses keys. After `page:import`, `import:`
//! copies the accounts, and `tcno:missing`, `encrypted`, `unreadable` and `failed` show what can go wrong.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions, mock_elapsed_time};
use raswitcher::{
    demo::{self, Demo},
    desk::Desk,
    texts,
    ui::{MenuAction, Page, State},
    window::Window,
    worker::{Address, Backend, TcnoState},
};
use raswitcher_core::error::Problem;
use slint::{ComponentHandle, LogicalPosition, LogicalSize, Model, platform::WindowEvent};

type Error = Box<dyn std::error::Error>;

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [file, scale, actions @ ..] = arguments.as_slice() else {
        return Err("usage: picture <file.png> <scale> [action]...".into());
    };
    let options = TestingBackendOptions {
        mock_time: true,
        renderer_name: Some("software".into()),
        ..Default::default()
    };
    slint::platform::set_platform(Box::new(TestingBackend::new(options)))?;

    let mockup = actions.iter().any(|action| action == "mockup");
    let demo = if mockup {
        Demo::mockup()
    } else {
        Demo::accounts()
    };
    let demo = if actions.iter().any(|action| action == "known-edge") {
        demo.with_edge_known()
    } else {
        demo
    };
    let demo = if actions.iter().any(|action| action == "import-edge") {
        demo.with_edge_import()
    } else {
        demo
    };
    if let Some(count) = actions.iter().find_map(|a| a.strip_prefix("accounts:")) {
        leave(&demo, count.parse()?)?;
    }
    let window = Window::new(Arc::new(demo))?;
    let ui = window.ui();
    ui.global::<State>().set_round(true);
    let scale_factor = scale.parse()?;
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    let size = actions.iter().find_map(|a| a.strip_prefix("size:"));
    let (width, height) = size
        .unwrap_or("712x632")
        .split_once('x')
        .ok_or("size:<width>x<height>")?;
    let size = LogicalSize::new(width.parse()?, height.parse()?);
    ui.window().set_size(size.to_physical(scale_factor));
    ui.show()?;
    window.paint();
    for action in actions {
        act(&window, action)?;
        settle(&window);
    }

    let pixels = ui.window().take_snapshot()?;
    let (width, height) = (pixels.width(), pixels.height());
    let color = image::ColorType::Rgba8;
    image::save_buffer(file, pixels.as_bytes(), width, height, color)?;
    Ok(())
}

fn leave(demo: &Demo, count: usize) -> Result<(), Error> {
    let content = demo.content();
    let launcher = content.launchers.first().ok_or("no launcher")?;
    for account in launcher.accounts.iter().skip(count) {
        let (launcher, account) = (launcher.id.clone(), account.id.clone());
        demo.remove(&Address { launcher, account })?;
    }
    Ok(())
}

fn act(window: &Window, action: &str) -> Result<(), Error> {
    let (name, value) = action.split_once(':').unwrap_or((action, ""));
    let change = window.changer();
    match name {
        // These are done before the window opens.
        "mockup" | "size" | "accounts" | "known-edge" | "import-edge" => {}
        "wait" => {
            let until = Instant::now() + Duration::from_secs_f32(value.parse()?);
            while Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                settle(window);
            }
        }
        "scroll" => {
            let position = LogicalPosition::new(400.0, 400.0);
            let delta_y = -value.parse::<f32>()?;
            let event = WindowEvent::PointerScrolled {
                position,
                delta_x: 0.0,
                delta_y,
            };
            window.ui().window().dispatch_event(event);
        }
        "warn" => change(&|desk| {
            let mut settings = desk.content.settings.unwrap_or_default();
            settings.warn = value == "on";
            desk.change_settings(settings);
        }),
        "stats" => change(&|desk| {
            let mut settings = desk.content.settings.unwrap_or_default();
            settings.stats = value == "on";
            desk.change_settings(settings);
        }),
        "clear" => change(&|desk| {
            desk.clear_stats();
            desk.clear_stats();
        }),
        "show" => change(&|desk| desk.show_launcher(value, true)),
        "hide" => change(&|desk| desk.show_launcher(value, false)),
        "choose" => window
            .ui()
            .global::<raswitcher::ui::State>()
            .invoke_choose_launcher_program(value.into()),
        "launcher" => change(&|desk| desk.open_launcher(value)),
        "page" => change(&|desk| {
            match value {
                "launchers" => desk.open_page(Page::Launchers),
                "known" => desk.open_page(Page::Known),
                "import" => desk.open_import(),
                "stats" => desk.open_page(Page::Stats),
                _ => desk.open_page(Page::Settings),
            };
        }),
        "import" => change(&Desk::run_import),
        "tcno" => change(&|desk| match value {
            "missing" => desk.tcno_folder_chosen(Err(Problem::TcnoNotFound.into())),
            "encrypted" => desk.tcno_folder_chosen(Err(Problem::TcnoEncrypted.into())),
            "unreadable" => desk.import_unreadable = vec!["Discord".into(), "Ubisoft".into()],
            _ => {
                let first = desk
                    .import_accounts
                    .iter()
                    .find(|a| a.state == TcnoState::Ready);
                let failed = first.map(|a| (a.launcher.clone(), a.id.clone()));
                desk.import_failed = failed.into_iter().collect();
                desk.page_note = Some(texts::partly_imported(3, 1));
            }
        }),
        "pick" => change(&|desk| desk.pick(value)),
        "search" => change(&|desk| desk.search(value)),
        "menu" => {
            let state = window.ui().global::<State>();
            state.set_menu_x(300.0);
            state.set_menu_y(268.0);
            state.invoke_open_menu(value.into());
        }
        "games" => {
            let state = window.ui().global::<State>();
            state.invoke_do_in_menu(MenuAction::Games, 0);
            while state.get_menu().row_count() < 2 {
                settle(window);
            }
        }
        // Presses keys, such as `keys:↓↓` or letters.
        "keys" => {
            for key in value.chars() {
                let text = match key {
                    '↓' => slint::platform::Key::DownArrow.into(),
                    '↑' => slint::platform::Key::UpArrow.into(),
                    letter => slint::SharedString::from(letter),
                };
                let window = window.ui().window();
                window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text });
            }
        }
        "switch" => change(&Desk::switch_to_picked),
        "add" => change(&Desk::add),
        "renew" => change(&Desk::renew),
        "edit" => change(&|desk| desk.edit(value)),
        "type" => change(&|desk| desk.type_label(value)),
        "picture" => window.ui().global::<State>().invoke_choose_picture(),
        "save" => change(&Desk::save),
        "remove" => change(&Desk::ask_to_remove),
        "yes" => change(&Desk::yes),
        "no" => change(&Desk::no),
        "problem" => {
            let problem = demo::problems()[value.parse::<usize>()?].clone();
            change(&|desk| desk.show(problem.clone()));
        }
        _ => return Err(format!("unknown action: {action}").into()),
    }
    Ok(())
}

/// Takes the reports of the jobs and lets the animations end.
fn settle(window: &Window) {
    window.ui().global::<State>().invoke_reported();
    for _ in 0..4 {
        mock_elapsed_time(Duration::from_millis(500));
    }
}
