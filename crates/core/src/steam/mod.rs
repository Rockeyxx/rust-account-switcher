//! Steam.

use crate::error::Result;
use crate::os::{Registry, Value};

pub mod connect_cache;
pub mod end_dates;
pub mod login_users;
pub mod root;
pub mod vdf;

/// Tells Steam which account to sign in at its next start. Without a name it asks for a sign-in.
pub fn write_auto_login(registry: &dyn Registry, login: &str) -> Result<()> {
    let key = root::key();
    if login.is_empty() {
        registry.delete_value(&key, "AutoLoginUser")?;
    } else {
        registry.set_value(&key, "AutoLoginUser", &Value::Text(login.into()))?;
    }
    registry.set_value(&key, "RememberPassword", &Value::Dword(1))
}
