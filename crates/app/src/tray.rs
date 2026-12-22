//! The icon next to the clock, with the accounts used last in its menu.

use raswitcher_core::APP_NAME;
use slint::{Image, PlatformError};
use time::OffsetDateTime;

use crate::{
    ui::{self, TrayAccount},
    views::Content,
    window::updated,
};

/// The icon is there until this is dropped.
pub struct Tray(ui::Tray);

impl Tray {
    /// `switch` gets the IDs of the launcher and of the account.
    pub fn new(
        open: impl Fn() + 'static,
        quit: impl Fn() + 'static,
        switch: impl Fn(&str, &str) + 'static,
    ) -> Result<Self, PlatformError> {
        let tray = ui::Tray::new()?;
        tray.on_open(open);
        tray.on_quit(quit);
        tray.on_switch(move |launcher, account| switch(&launcher, &account));
        tray.set_name(APP_NAME.into());
        tray.set_logo(icon());
        Ok(Self(tray))
    }

    /// Brings the menu up to date.
    pub fn show(&self, content: &Content, now: OffsetDateTime, visible: bool) {
        let accounts = accounts(content, now);
        self.0
            .set_accounts(updated(&self.0.get_accounts(), accounts));
        self.0.set_stays(visible);
    }
}

/// Twice the size on a normal screen, so that it stays sharp on a larger scale.
fn icon() -> Image {
    let logo = include_str!("../assets/raswitcher.svg");
    let sized = logo.replacen("<svg ", "<svg width=\"32\" height=\"32\" ", 1);
    Image::load_from_svg_data(sized.as_bytes()).unwrap_or_default()
}

fn accounts(content: &Content, now: OffsetDateTime) -> Vec<TrayAccount> {
    let last = content.last_used(now).into_iter();
    last.map(|(launcher, account)| TrayAccount {
        launcher: launcher.id.as_str().into(),
        account: account.id.as_str().into(),
        title: title(account.shown_name(), &launcher.name).into(),
    })
    .collect()
}

/// Windows puts what follows a tab on the right side of the menu, and draws a line below the letter
/// after a single `&`.
fn title(account: &str, launcher: &str) -> String {
    if cfg!(windows) {
        let plain = |text: &str| text.replace('&', "&&").replace('\t', " ");
        format!("{}\t{}", plain(account), plain(launcher))
    } else {
        format!("{account} · {launcher}")
    }
}

#[cfg(all(test, feature = "demo"))]
mod tests {
    use super::*;
    use crate::{demo::Demo, worker::Backend};

    #[test]
    fn the_menu_has_the_five_accounts_used_last() {
        let demo = Demo::mockup();
        let now = demo.clock().now();
        let content = demo.content();
        let menu = accounts(&content, now);
        assert_eq!(menu.len(), 5);
        let mut before = None;
        for item in menu {
            let launcher = content.launcher(&item.launcher).unwrap();
            let account = launcher.account(&item.account).unwrap();
            assert!(!launcher.is_active(account));
            assert!(before.is_none_or(|before| before >= account.last_used));
            before = Some(account.last_used);
        }
    }

    #[test]
    fn a_name_cannot_change_the_menu() {
        let title = title("Tom & Jerry", "Steam");
        let wanted = if cfg!(windows) {
            "Tom && Jerry\tSteam"
        } else {
            "Tom & Jerry · Steam"
        };
        assert_eq!(title, wanted);
    }
}
