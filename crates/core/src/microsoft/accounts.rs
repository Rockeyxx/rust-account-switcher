//! The Microsoft accounts that Windows knows.

use crate::error::Result;
use crate::launcher::Known;
use crate::os::{Hive, Key, Registry, Value};

/// Has one key per mail address.
const ADDRESSES: &str = r"Software\Microsoft\IdentityCRL\UserExtendedProperties";

/// What Windows says about the Xbox profile in use. The Xbox app fills it in.
pub(super) fn xbox_live() -> Key {
    Key::new(Hive::CurrentUser, r"Software\Microsoft\XboxLive")
}

/// A text of the registry, or nothing if it is missing or empty.
pub(super) fn text(
    registry: &(impl Registry + ?Sized),
    key: &Key,
    name: &str,
) -> Result<Option<String>> {
    Ok(match registry.value(key, name)? {
        Some(Value::Text(text)) if !text.trim().is_empty() => Some(text.trim().into()),
        _ => None,
    })
}

/// Every account once, with its ID in upper case and one of its mail addresses.
pub fn known(registry: &(impl Registry + ?Sized)) -> Result<Vec<Known>> {
    let addresses = Key::new(Hive::CurrentUser, ADDRESSES);
    let of_xbox = text(registry, &xbox_live(), "UserName")?;
    let mut accounts: Vec<Known> = Vec::new();
    for address in registry.keys_below(&addresses)? {
        let key = Key::new(Hive::CurrentUser, format!(r"{ADDRESSES}\{address}"));
        let Some(id) = text(registry, &key, "puid")? else {
            continue;
        };
        let id = id.to_uppercase();
        let shown = of_xbox
            .as_ref()
            .is_some_and(|of_xbox| of_xbox.to_lowercase() == address.to_lowercase());
        match accounts.iter_mut().find(|account| account.id == id) {
            Some(account) if shown => account.login = address,
            Some(_) => {}
            None => accounts.push(Known {
                id,
                login: address,
                ..Known::default()
            }),
        }
    }
    Ok(accounts)
}

/// The mail address of the account with this ID.
pub(super) fn address(registry: &(impl Registry + ?Sized), id: &str) -> Result<Option<String>> {
    let mut accounts = known(registry)?.into_iter();
    let account = accounts.find(|account| account.id.eq_ignore_ascii_case(id));
    Ok(account.map(|account| account.login))
}
