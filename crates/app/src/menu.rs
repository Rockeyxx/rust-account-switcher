//! The menu of an account: what a right-click offers, and the list of the installed Steam games.

use raswitcher_core::{
    launcher::{Status, Wish},
    steam::library::Game,
};

use crate::{
    texts,
    ui::{MenuAction, MenuItem},
    views::{Account, Kind, Launcher, Life},
};

pub struct Menu {
    /// The ID of the account.
    pub account: String,
    pub page: Page,
}

pub enum Page {
    Actions,
    /// The games are being read.
    Reading,
    Games(Vec<Game>),
}

pub fn items(menu: &Menu, launcher: &Launcher, account: &Account, life: Life) -> Vec<MenuItem> {
    let name = account.shown_name();
    let games: &[Game] = match &menu.page {
        Page::Actions => return actions(launcher, account, life),
        Page::Reading => &[],
        Page::Games(games) => games,
    };
    let back = MenuItem {
        hint: "Esc".into(),
        ..item("Back", MenuAction::Back)
    };
    let games = games.iter().enumerate().map(|(at, game)| MenuItem {
        line: at == 0,
        heading: match at {
            0 => format!("Switch to {name} and start").into(),
            _ => "".into(),
        },
        game: game.number.cast_signed(),
        ..item(&game.name, MenuAction::Game)
    });
    std::iter::once(back).chain(games).collect()
}

fn actions(launcher: &Launcher, account: &Account, life: Life) -> Vec<MenuItem> {
    use MenuAction::{
        Away, CopyId, CopyLink, Edit, Games, Invisible, OfflineMode, Online, Remove, Switch,
    };
    let is_active = launcher.is_active(account);
    let is_steam = launcher.kind == Kind::Steam;
    let mut items = vec![];
    if !is_active {
        items.push(MenuItem {
            strong: true,
            hint: "Enter".into(),
            ..item(&texts::switch_to(account.shown_name(), life), Switch)
        });
    }
    // An ended login needs a new sign-in, and only the user decides about it in Steam's window.
    if is_steam && !is_active && life != Life::Ended {
        items.push(MenuItem {
            line: true,
            heading: "Switch and appear as".into(),
            ..item("Online", Online)
        });
        items.push(item("Away", Away));
        items.push(item("Invisible", Invisible));
        items.push(MenuItem {
            line: true,
            ..item("Switch in offline mode", OfflineMode)
        });
        items.push(item("Switch and start a game", Games));
    }
    if is_steam {
        let link = format!("https://steamcommunity.com/profiles/{}", account.id);
        items.push(MenuItem {
            line: !items.is_empty(),
            copies: link.into(),
            ..item("Copy profile link", CopyLink)
        });
        items.push(MenuItem {
            copies: account.id.as_str().into(),
            ..item("Copy Steam ID", CopyId)
        });
    }
    items.push(MenuItem {
        line: !items.is_empty(),
        hint: "F2".into(),
        ..item("Change name or picture", Edit)
    });
    if !is_active {
        items.push(item("Remove account", Remove));
    }
    items
}

fn item(text: &str, action: MenuAction) -> MenuItem {
    MenuItem {
        text: text.into(),
        action,
        ..MenuItem::default()
    }
}

/// The line below the entries.
pub fn note(menu: &Menu) -> &'static str {
    match &menu.page {
        Page::Reading => "Reading the installed games",
        Page::Games(games) if games.is_empty() => "No installed games were found",
        _ => "",
    }
}

/// How an entry starts an account of Steam. Nothing for the entries that do something else.
pub fn wish(action: MenuAction, game: i32) -> Option<Wish> {
    Some(match action {
        MenuAction::Online => Wish::Appear(Status::Online),
        MenuAction::Away => Wish::Appear(Status::Away),
        MenuAction::Invisible => Wish::Appear(Status::Invisible),
        MenuAction::OfflineMode => Wish::OfflineMode,
        MenuAction::Game => Wish::Game(game.cast_unsigned()),
        _ => return None,
    })
}

/// The place of the game that these letters mean: the next one that begins with them, or otherwise
/// one that contains them. One letter again goes on to the next game. Nothing is found for a key
/// that is no letter.
pub fn find_game(items: &[MenuItem], typed: &str, at: usize) -> Option<usize> {
    let typed = typed.to_lowercase();
    let is_key = |c: char| c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c);
    if typed.is_empty() || typed.contains(is_key) {
        return None;
    }
    let from = at + usize::from(typed.chars().count() == 1);
    let find = |fits: &dyn Fn(&str) -> bool| {
        let places = (from..items.len()).chain(0..from.min(items.len()));
        let mut games = places.filter(|&at| items[at].action == MenuAction::Game);
        games.find(|&at| fits(&items[at].text.to_lowercase()))
    };
    find(&|name| name.starts_with(&typed)).or_else(|| find(&|name| name.contains(&typed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_finds_a_game() {
        let mut items = vec![item("Back", MenuAction::Back)];
        let names = ["Balatro", "Celeste", "Counter-Strike 2", "Team Fortress 2"];
        items.extend(names.map(|name| item(name, MenuAction::Game)));
        for (typed, at, found) in [
            ("b", 0, Some(1)),
            ("c", 1, Some(2)),
            ("c", 2, Some(3)),
            ("c", 3, Some(2)),
            ("co", 2, Some(3)),
            ("co", 3, Some(3)),
            ("team f", 4, Some(4)),
            ("strike", 0, Some(3)),
            ("x", 1, None),
            ("", 1, None),
            ("\u{f700}", 1, None),
        ] {
            assert_eq!(find_game(&items, typed, at), found, "{typed} from {at}");
        }
    }
}
