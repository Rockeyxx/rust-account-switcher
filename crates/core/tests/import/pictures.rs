//! Which pictures of TcNo come along, and whether they become the user's own.
//!
//! On Windows, some launchers have the same folder in both versions, because its name differs only in
//! capital letters. So these tests compare the contents of the files.

use std::fs;

use raswitcher_core::import::pictures::find;
use raswitcher_core::launcher::KEYS;
use raswitcher_core::recipe::catalog::CATALOG;

use crate::tcno::Tcno;

const PROFILES: &str = "wwwroot/img/profiles";
/// From TcNo's history. Neither version has it in the folder of these tests.
const QUESTION_MARK: &[u8] = include_bytes!("../files/tcno/question-mark.webp");
/// It becomes the user's own picture.
const OWN: bool = true;

/// The content of the picture, and whether it becomes the user's own.
fn picture(from: &Tcno, launcher: &str, id: &str) -> Option<(String, bool)> {
    let before = from.everything();
    let found = find(from.data(), launcher, id);
    assert!(from.everything() == before, "TcNo's folder has changed");
    found.map(|found| {
        let content = fs::read(found.file).unwrap();
        (String::from_utf8_lossy(&content).into_owned(), found.own)
    })
}

/// TcNo with only this picture, whose content is `made up`.
fn only(file: &str) -> Tcno {
    let from = Tcno::new();
    from.write(&format!("{PROFILES}/{file}"), "made up");
    from
}

fn made_up(own: bool) -> Option<(String, bool)> {
    Some(("made up".into(), own))
}

#[test]
fn a_picture_with_the_mark_of_version_4_is_the_users_own() {
    let from = only("discord/a.png");
    assert_eq!(picture(&from, "Discord", "a"), made_up(!OWN));
    from.write(&format!("{PROFILES}/discord/a.manual_profile"), "");
    assert_eq!(picture(&from, "Discord", "a"), made_up(OWN));
    // Even a default one, because the user has chosen it.
    from.write(&format!("{PROFILES}/discord/a.png"), QUESTION_MARK);
    assert!(picture(&from, "Discord", "a").is_some_and(|(_, own)| own));

    // The app cannot show a film, and the older picture is not what the user sees in TcNo.
    let from = only("Riot Games/a.jpg");
    from.write(&format!("{PROFILES}/riot_games/a.webm"), "a film");
    from.write(&format!("{PROFILES}/riot_games/a.manual_profile"), "");
    assert_eq!(picture(&from, "Riot Games", "a"), None);
}

#[test]
fn a_default_picture_does_not_come_along() {
    for folder in ["Epic Games", "epic_games"] {
        let from = only(&format!("{folder}/a.jpg"));
        assert_eq!(picture(&from, "Epic Games", "a"), made_up(OWN));
        for default in ["BasicDefault.png", "platform/Epic GamesDefault.png"] {
            let from = only(&format!("{folder}/a.jpg"));
            // The user has replaced it.
            from.write(&format!("wwwroot/img/{default}"), "made up");
            assert_eq!(picture(&from, "Epic Games", "a"), None, "{default}");
            // Only one of the same size.
            from.write(&format!("wwwroot/img/{default}"), "another");
            assert_eq!(picture(&from, "Epic Games", "a"), made_up(OWN));
        }
        let from = Tcno::new();
        from.write(&format!("{PROFILES}/{folder}/a.jpg"), QUESTION_MARK);
        assert_eq!(picture(&from, "Epic Games", "a"), None);
    }
    // The next one counts then.
    let from = only("Jagex/a.jpg");
    from.write(&format!("{PROFILES}/Jagex/a.png"), QUESTION_MARK);
    assert_eq!(picture(&from, "Jagex", "a"), made_up(OWN));
}

/// Without a source, the picture can only come from the user, or nothing would ever replace it.
#[test]
fn only_a_picture_that_the_launcher_replaces_is_not_the_users_own() {
    let recipes = || KEYS.into_iter().filter(|key| CATALOG.recipe(key).is_ok());
    let replaced = |folder: &dyn Fn(&str) -> String| {
        let is_replaced = |key: &&str| {
            let from = only(&format!("{}/a.jpg", folder(key)));
            let found = picture(&from, key, "a");
            let (content, own) = found.unwrap_or_else(|| panic!("{key} has no picture"));
            assert_eq!(content, "made up");
            own != OWN
        };
        let mut keys: Vec<_> = recipes().filter(is_replaced).collect();
        keys.sort_unstable();
        keys
    };
    let version_4 = |key: &str| {
        let name = key.to_lowercase().replace(' ', "_");
        name.replace([':', '(', ')', '.', '\'', '&'], "")
    };
    assert_eq!(
        replaced(&version_4),
        [
            "Discord",
            "Discord Canary",
            "Discord PTB",
            "GOG Galaxy",
            "Origin",
            "Riot Games",
            "Rockstar",
            "Steam",
            "Ubisoft",
        ]
    );
    // The C# version could not load the pictures of Riot, and it has a folder of its own for them.
    assert_eq!(
        replaced(&|key| key.replace(':', "")),
        [
            "Discord",
            "Discord Canary",
            "Discord PTB",
            "GOG Galaxy",
            "Origin",
            "Rockstar",
            "Steam",
            "Ubisoft",
        ]
    );
}

#[test]
fn the_older_version_leaves_characters_out_of_its_names() {
    let key = "Arena Breakout: Infinite";
    let folder = "Arena Breakout Infinite";
    for (id, file) in [
        ("a", "a.jpg"),
        ("a/b:*?", "ab.jpg"),
        ("nova#1", "nova-1.png"),
        ("nova#1", "nova#1.jpg"),
    ] {
        let from = only(&format!("{folder}/{file}"));
        assert_eq!(picture(&from, key, id), made_up(OWN), "{id}, {file}");
    }
    for (id, file) in [
        ("../outside", "../outside.jpg"),
        ("..\\outside", "../outside.jpg"),
        ("::", ".jpg"),
        ("", ".jpg"),
    ] {
        let from = only(&format!("{folder}/{file}"));
        assert_eq!(picture(&from, key, id), None, "{id}");
    }
}

#[test]
fn what_version_4_shows_comes_first() {
    let from = only("GOG Galaxy/a.png");
    assert_eq!(picture(&from, "GOG Galaxy", "a"), made_up(!OWN));
    from.write(&format!("{PROFILES}/gog_galaxy/a.webp"), "newer");
    let newer = Some(("newer".into(), !OWN));
    assert_eq!(picture(&from, "GOG Galaxy", "a"), newer);
}
