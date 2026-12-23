//! What GitHub answers about a made-up release 1.2.3, for the tests of the update.

use raswitcher_core::os::fake::Fake;

pub const LATEST: &str =
    "https://api.github.com/repos/Rockeyxx/rust-account-switcher/releases/latest";
pub const DOWNLOADS: &str =
    "https://github.com/Rockeyxx/rust-account-switcher/releases/download/v1.2.3";
pub const NAME: &str = "RASwitcher-1.2.3-setup.exe";

pub const INSTALLER: &[u8] = include_bytes!("installer");
pub const MAIN: &str = include_str!("main.pub");
pub const SPARE: &str = include_str!("spare.pub");
pub const BY_MAIN: &[u8] = include_bytes!("main.minisig");

/// The file of a release, as GitHub describes it.
pub fn file(name: &str, url: &str) -> String {
    format!(r#"{{"name": "{name}", "size": 1, "browser_download_url": "{url}"}}"#)
}

pub fn answer(tag: &str, files: &[String]) -> String {
    let files = files.join(", ");
    format!(r#"{{"tag_name": "{tag}", "name": "A release", "assets": [{files}]}}"#)
}

/// Both files of version 1.2.3.
pub fn both() -> [String; 2] {
    let signature = format!("{NAME}.minisig");
    [NAME, &signature].map(|name| file(name, &format!("{DOWNLOADS}/{name}")))
}

/// Puts these two files of version 1.2.3 on the made-up GitHub.
pub fn offer(pc: &Fake, installer: &[u8], signature: &[u8]) {
    pc.answer(LATEST, answer("v1.2.3", &both()));
    pc.answer(&format!("{DOWNLOADS}/{NAME}"), installer);
    pc.answer(&format!("{DOWNLOADS}/{NAME}.minisig"), signature);
}
