use raswitcher_core::recipe::catalog::CATALOG;
use raswitcher_core::recipe::install::{
    all_shortcuts, programs_of_shortcuts, show_new, with_title,
};
use raswitcher_core::settings::Settings;
#[cfg(windows)]
use raswitcher_core::{
    os::{Folder, Folders, fake::Fake},
    recipe::install::Search,
};
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args.len()) {
        ("PortShortcuts", 3) => {
            let files = Files::new(&args[0])?;
            let environment = files.environment(&args[1])?;
            let title = args[2].as_str()?.trim();
            let all = all_shortcuts(&environment);
            let found: Vec<_> = with_title(&all, title)
                .filter(|_| !title.is_empty())
                .map(|path| files.take_out(path.to_str().unwrap()).replace('\\', "/"))
                .collect();
            json!((!found.is_empty()).then_some(found))
        }
        ("PortProgramOfShortcut", 4) => {
            let files = Files::new(&args[0])?;
            for entry in args[0].as_array()? {
                if let Some((name, target)) = entry.as_str()?.split_once("=to:") {
                    let file = files.put_in(&format!("{{root}}/{name}"));
                    let target = files.put_in(target).replace('/', "\\");
                    std::fs::write(file, shortcut_to(&target)).unwrap();
                }
            }
            let environment = files.environment(&args[1])?;
            let (titles, name) = (args[2].as_str()?, args[3].as_str()?);
            let found = programs_of_shortcuts(&all_shortcuts(&environment), titles, name).next();
            let found = found.unwrap_or_default();
            json!(files.take_out(found.to_str().unwrap()).replace('\\', "/"))
        }
        ("PortShownLaunchers", 5) => {
            let files = Files::new(&args[0])?;
            let environment = files.environment(&args[1])?;
            let list = |index: usize| -> Option<Vec<String>> {
                serde_json::from_value(args[index].clone()).ok()
            };
            let (names, known, shown) = (list(2)?, list(3)?, list(4)?);
            let mut settings = Settings {
                known,
                ..Settings::default()
            };
            for name in shown {
                settings.launchers.entry(name).or_default().shown = true;
            }
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            show_new(&mut settings, &names, |name| {
                let recipe = CATALOG.recipe(name).unwrap();
                recipe.installed_program(&environment).is_some()
            });
            let is_shown = |name: &&&str| settings.launchers.get(**name).is_some_and(|l| l.shown);
            let now: Vec<_> = names.iter().filter(is_shown).collect();
            json!((!now.is_empty()).then_some(now))
        }
        _ => return None,
    };
    Some(Ok(result))
}

/// In Go, `portShortcut` makes the same one.
fn shortcut_to(target: &str) -> Vec<u8> {
    const INFO_HEADER: usize = 28;
    let mut data = vec![0; 76];
    data[0] = 76;
    data[4..20].copy_from_slice(&[1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    data[20] = 2;
    let path = [target.as_bytes(), &[0, 0]].concat();
    let suffix = INFO_HEADER + target.len() + 1;
    for number in [
        INFO_HEADER + path.len(),
        INFO_HEADER,
        1,
        0,
        INFO_HEADER,
        0,
        suffix,
    ] {
        data.extend(u32::try_from(number).unwrap().to_le_bytes());
    }
    data.extend(path);
    data
}

/// Oculus and its successor have the same shortcut, but not the same program.
#[cfg(windows)]
#[test]
fn a_shortcut_leads_only_to_the_launcher_whose_program_is_there() {
    let root = tempfile::tempdir().unwrap();
    let system = Fake::new(root.path());
    let menu = system.folder(Folder::Roaming).unwrap();
    let menu = menu.join("Microsoft/Windows/Start Menu/Programs");
    std::fs::create_dir_all(&menu).unwrap();
    let programs = [
        ("Oculus", "OculusClient.exe"),
        ("Meta Horizon Link", "Client.exe"),
    ];
    for (there, name) in programs {
        let program = root.path().join("Games").join(there).join(name);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        let shortcut = shortcut_to(program.to_str().unwrap());
        std::fs::write(menu.join("Meta Quest Link.lnk"), shortcut).unwrap();
        for (key, _) in programs {
            let search = Search::default();
            let found = search.find(&system, key, CATALOG.recipe(key).unwrap());
            let wanted = (key == there).then(|| program.clone());
            assert_eq!(
                found.map(|found| found.program),
                wanted,
                "{key} with {there}"
            );
        }
    }
}
