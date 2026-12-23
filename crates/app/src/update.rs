//! Looks for a newer release, downloads its installer, checks it and starts it.
//!
//! Only a signature decides which program runs. The answer of GitHub, the network and the folder of
//! the download can all belong to somebody else, so nothing they say is trusted: one of the
//! project's two keys has to have signed the bytes of the installer together with its version and
//! its name, and this version has to be higher than the running one. What does not fit exactly is
//! refused, and nothing is repaired or guessed.
//!
//! Another program of the same Windows user could replace the app itself. This code cannot prevent
//! that. It only makes sure that the update opens no new way for it.

use std::{
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use minisign_verify::{PublicKey, Signature};
use raswitcher_core::{
    error::{Error, Problem, Result},
    fsutil,
    os::{Request, Start, System},
    settings::Settings,
};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::{os::hold, texts};

const ADDRESS: &str = "https://api.github.com/repos/Rockeyxx/rust-account-switcher/releases/latest";
const ADDRESS_HOSTS: &[&str] = &["api.github.com"];
const DOWNLOAD_HOSTS: &[&str] = &["github.com", "*.githubusercontent.com"];

/// GitHub allows 125,000 characters for the notes of a release. As JSON they can take a few times
/// that.
const ANSWER_BYTES: u64 = 1 << 20;
const ANSWER_TIME: Duration = Duration::from_secs(10);
/// A signature of the newer kind (SLH-DSA) has 11 KB as text, one of the older kind 300 bytes.
const SIGNATURE_BYTES: u64 = 64 << 10;
const SIGNATURE_TIME: Duration = Duration::from_secs(30);
/// Eight times the installer of December 2026, which has 7.5 MB. A version that is installed somewhere
/// can never load a larger one, so there is room to grow. It still fits into the memory of any PC.
const INSTALLER_BYTES: u64 = 64 << 20;
/// With the signature, a download takes at most 10 minutes.
const INSTALLER_TIME: Duration = Duration::from_secs(10 * 60 - SIGNATURE_TIME.as_secs());

const PAUSE: time::Duration = time::Duration::days(1);

/// The project's two keys. An installed version accepts only what one of these has signed, so they
/// can never be replaced in one step: a new pair needs an update that is signed with an old key.
#[cfg(any(test, not(feature = "demo")))]
const KEYS: [&str; 2] = [
    include_str!("../assets/update.pub"),
    include_str!("../assets/update-spare.pub"),
];

/// `/UPDATE=1` belongs to `installer/raswitcher.iss`: the installer opens the app again at the end.
/// The others are Inno Setup's own: no window, no first question, and no restart of the PC.
///
/// `/SUPPRESSMSGBOXES` is left out on purpose. The app is closed by then, so only the installer
/// itself can say that something went wrong.
const OPTIONS: [&str; 4] = ["/VERYSILENT", "/SP-", "/NORESTART", "/UPDATE=1"];

// Versions

/// Three numbers. They are compared one by one, so 1.10.0 is higher than 1.9.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// The version of this program.
    pub fn own() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml has three numbers")
    }

    /// Only the one way to write a version, such as `1.2.3`. `01.2.3` and `1.2.3-beta` are none.
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(|part| part.parse().ok());
        let version = Self(numbers.next()??, numbers.next()??, numbers.next()??);
        // `parse` also takes `+1` and `01`, and there can be a fourth number.
        (version.to_string() == text).then_some(version)
    }

    fn installer(self) -> String {
        format!("RASwitcher-{self}-setup.exe")
    }

    /// The text that the signature covers together with the file.
    fn signed_text(self) -> String {
        format!("version:{self} file:{}", self.installer())
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

// What the settings keep

/// Whether it is time to look for a new version. That is at most once a day. A last check in the
/// future means that the clock was set back, and must not stop the checks until that day comes.
pub fn is_due(settings: &Settings, now: OffsetDateTime) -> bool {
    settings
        .last_update_check
        .is_none_or(|last| last > now || now - last >= PAUSE)
}

/// Keeps what [`Updates::look`] has found, and when. A failed look counts as one for this day as
/// well, and leaves a version that was found before.
pub fn remember(settings: &mut Settings, now: OffsetDateTime, looked: &Result<Option<Version>>) {
    settings.last_update_check = Some(now);
    if let Ok(found) = looked {
        settings.update_version = found.map(|version| version.to_string());
    }
}

/// The version for the Update button, also after a restart of the app.
pub fn offered(settings: &Settings, own: Version) -> Option<Version> {
    Version::parse(settings.update_version.as_deref()?).filter(|found| *found > own)
}

/// The note at the first start after an update. Keeps the version for the next time.
pub fn note(settings: &mut Settings, own: Version) -> Option<String> {
    let last = settings.last_version.replace(own.to_string());
    let last = Version::parse(&last?)?;
    (last < own).then(|| texts::updated(own))
}

// The update

/// Where the updates come from, and whose signature counts.
#[derive(Clone)]
pub struct Source {
    address: String,
    address_hosts: &'static [&'static str],
    download_hosts: &'static [&'static str],
    keys: Vec<PublicKey>,
}

impl Source {
    /// Where this build gets its updates from.
    #[cfg(not(feature = "demo"))]
    pub fn of_this_build(_: &dyn System) -> Option<Self> {
        Self::new(KEYS).ok()
    }

    /// The keys are those of the tests. Nobody has their secret halves any more, so an update needs
    /// the variables.
    #[cfg(feature = "demo")]
    pub fn of_this_build(system: &dyn System) -> Option<Self> {
        let keys = [
            include_str!("../tests/update/main.pub"),
            include_str!("../tests/update/spare.pub"),
        ];
        Self::new(keys).ok()?.with_variables(system).ok()
    }

    /// The project's releases. `keys` are the contents of `update.pub` and `update-spare.pub`.
    pub fn new(keys: [&str; 2]) -> Result<Self> {
        let keys = keys.into_iter().map(PublicKey::decode);
        Ok(Self {
            address: ADDRESS.into(),
            address_hosts: ADDRESS_HOSTS,
            download_hosts: DOWNLOAD_HOSTS,
            keys: keys.collect::<Result<_, _>>().map_err(unusable_key)?,
        })
    }

    /// For check 7 of the design: a server on this PC takes the place of GitHub, and one key the
    /// place of both. The key is the second line of a `.pub` file.
    #[cfg(feature = "demo")]
    pub fn with_variables(mut self, system: &dyn System) -> Result<Self> {
        const THIS_PC: &[&str] = &["127.0.0.1"];
        if let Some(address) = system.variable("RASWITCHER_UPDATE_URL") {
            self.address = address;
            self.address_hosts = THIS_PC;
            self.download_hosts = THIS_PC;
        }
        if let Some(key) = system.variable("RASWITCHER_UPDATE_KEY") {
            self.keys = vec![PublicKey::from_base64(&key).map_err(unusable_key)?];
        }
        Ok(self)
    }
}

fn unusable_key(_: minisign_verify::Error) -> Error {
    Error::unexpected("a key for updates cannot be read")
}

/// What the display shows. `texts.rs` holds the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Downloading(Version),
    Checking,
    Installing,
}

/// Why nothing was installed.
#[derive(Debug)]
pub struct Failed {
    /// For the display.
    pub problem: Problem,
    /// For the log.
    pub error: Error,
}

impl Failed {
    fn not_downloaded(error: Error) -> Self {
        Self {
            problem: Problem::UpdateNotDownloaded,
            error,
        }
    }

    fn not_installed(error: Error) -> Self {
        Self {
            problem: Problem::UpdateNotInstalled,
            error,
        }
    }

    fn not_genuine(error: Error) -> Self {
        Self {
            problem: Problem::UpdateNotGenuine,
            error,
        }
    }
}

/// The answer of GitHub. It has more fields, which do not matter here.
#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// A newer version with the addresses of its two files.
struct Release {
    version: Version,
    installer: String,
    signature: String,
}

pub struct Updates<'a> {
    system: &'a dyn System,
    source: Source,
    /// `Update` in the folder of the app.
    folder: PathBuf,
    own: Version,
}

impl<'a> Updates<'a> {
    /// `folder` is the folder of the app, such as `%LocalAppData%\RASwitcher`.
    pub fn new(system: &'a dyn System, source: Source, folder: &Path, own: Version) -> Self {
        Self {
            system,
            source,
            folder: folder.join("Update"),
            own,
        }
    }

    /// Asks once for the newest version, and returns it if it is higher than the own one. An error
    /// is only for the log, and counts as no newer version.
    pub fn look(&self) -> Result<Option<Version>> {
        Ok(self.newer()?.map(|release| release.version))
    }

    /// Downloads the installer of the newest version, checks it and starts it. After that the app
    /// has to end within 3 minutes, because the installer waits for that.
    ///
    /// `offered` is the version on the button. The addresses are asked for again, because the button
    /// can be older than the app's last start, and a release can be withdrawn. If there is an even
    /// newer version by now, that one is installed, but never one below the button's.
    pub fn install(&self, offered: Version, mut step: impl FnMut(Step)) -> Result<(), Failed> {
        step(Step::Downloading(offered));
        let release = self.newer().map_err(Failed::not_downloaded)?;
        let release = release.filter(|release| release.version >= offered);
        let gone = || Failed::not_downloaded(Error::unexpected("the offered version is gone"));
        let release = release.ok_or_else(gone)?;
        if release.version != offered {
            step(Step::Downloading(release.version));
        }
        let signature = self.download(&release.signature, SIGNATURE_BYTES, SIGNATURE_TIME);
        let signature = signature.map_err(Failed::not_downloaded)?;
        let installer = self.download(&release.installer, INSTALLER_BYTES, INSTALLER_TIME);
        let installer = installer.map_err(Failed::not_downloaded)?;

        step(Step::Checking);
        // In memory, so that a file without a valid signature never gets on the disk.
        self.check(release.version, &installer, &signature)
            .map_err(Failed::not_genuine)?;

        step(Step::Installing);
        self.start(release.version, &installer)
    }

    /// Deletes the downloaded installer. The app does this at every start, but only the copy that
    /// has the place of the window, because another one could be downloading. While the installer
    /// still runs, this waits for 5 seconds and then fails, and the next start does it.
    ///
    /// If the folder or something in it is a link, only the link is deleted.
    pub fn empty_folder(&self) -> Result<()> {
        fsutil::remove(&self.folder)
    }

    fn newer(&self) -> Result<Option<Release>> {
        if self.system.is_elevated() {
            // Everything it downloads would get these rights as well.
            return Err(Error::unexpected("no update with administrator rights"));
        }
        let answer = self.system.get(&Request {
            url: &self.source.address,
            hosts: self.source.address_hosts,
            max_bytes: ANSWER_BYTES,
            max_time: ANSWER_TIME,
        })?;
        let answer: Answer = serde_json::from_slice(&answer)
            .map_err(|_| Error::unexpected("the answer about the newest version"))?;
        let version = answer.tag_name.strip_prefix('v').and_then(Version::parse);
        let version = version.ok_or_else(|| Error::unexpected("the tag of a release"))?;
        if version <= self.own {
            return Ok(None);
        }
        let name = version.installer();
        Ok(Some(Release {
            version,
            signature: only(&answer.assets, &format!("{name}.minisig"))?,
            installer: only(&answer.assets, &name)?,
        }))
    }

    fn download(&self, url: &str, max_bytes: u64, max_time: Duration) -> Result<Vec<u8>> {
        self.system.get(&Request {
            url,
            hosts: self.source.download_hosts,
            max_bytes,
            max_time,
        })
    }

    fn check(&self, version: Version, installer: &[u8], signature: &[u8]) -> Result<()> {
        let signature = std::str::from_utf8(signature).ok();
        let signature = signature.and_then(|text| Signature::decode(text).ok());
        let signature = signature.ok_or_else(|| Error::unexpected("not a signature"))?;
        let keys = &self.source.keys;
        // The project never makes the outdated kind of signature.
        const OUTDATED_TOO: bool = false;
        let signed_by = |key: &PublicKey| key.verify(installer, &signature, OUTDATED_TOO).is_ok();
        if !keys.iter().any(signed_by) {
            return Err(Error::unexpected("not signed by the project"));
        }
        // Only now, because the keys cover this text too. Without it, somebody could offer an older
        // installer with its real signature under a new number.
        if signature.trusted_comment() != version.signed_text() {
            return Err(Error::unexpected("signed for something else"));
        }
        Ok(())
    }

    /// Writes the checked bytes to the disk and starts exactly these.
    fn start(&self, version: Version, installer: &[u8]) -> Result<(), Failed> {
        // Windows also loads libraries from the folder of a program, so nothing else may be there.
        self.empty_folder().map_err(Failed::not_installed)?;
        let path = self.folder.join(version.installer());
        fsutil::write(&path, installer).map_err(Failed::not_installed)?;
        let (file, program) = hold_checked(&path, installer)?;
        self.system
            .start(&Start {
                program,
                args: OPTIONS.map(Into::into).into(),
                hidden: false,
            })
            .map_err(Failed::not_installed)?;
        // Stays open until the app ends, because the installer reads its own file again after the
        // start.
        std::mem::forget(file);
        Ok(())
    }
}

/// Opens the written installer and compares it with the checked bytes.
///
/// Another program could change the file after it was written. Reading it again right before the
/// start would leave a moment between the two. So the file is opened first, in a way that Windows
/// lets nobody write, replace, move or delete it, and only then compared.
fn hold_checked(path: &Path, checked: &[u8]) -> Result<(File, PathBuf), Failed> {
    let (file, program) = hold(path).map_err(Failed::not_installed)?;
    let mut written = Vec::with_capacity(checked.len() + 1);
    (&file)
        .take(checked.len() as u64 + 1)
        .read_to_end(&mut written)
        .map_err(Error::system(|| "read the installer"))
        .map_err(Failed::not_installed)?;
    if written != checked {
        let changed = Error::unexpected("the installer has changed on the disk");
        return Err(Failed::not_genuine(changed));
    }
    Ok((file, program))
}

/// The address of the file with this name. Two files with the same name are as wrong as none.
fn only(assets: &[Asset], name: &str) -> Result<String> {
    let mut found = assets.iter().filter(|asset| asset.name == name);
    match (found.next(), found.next()) {
        (Some(asset), None) => Ok(asset.browser_download_url.clone()),
        _ => Err(Error::unexpected("the files of a release")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_three_numbers_and_nothing_else() {
        assert_eq!(Version::parse("1.20.3"), Some(Version(1, 20, 3)));
        assert_eq!(Version::parse("0.0.0"), Some(Version(0, 0, 0)));
        for text in [
            "",
            "1",
            "1.2",
            "1.2.",
            "1.2.3.4",
            "1.2.3.",
            "01.2.3",
            "1.2.03",
            "+1.2.3",
            "-1.2.3",
            "1.2.3-beta",
            "1.2.3 ",
            " 1.2.3",
            "1. 2.3",
            "1.2.3\n",
            "v1.2.3",
            "1.2.x",
            "1.2.\u{0663}",
            "1.2.4294967296",
            "../1.2.3",
        ] {
            assert_eq!(Version::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn versions_are_compared_number_by_number() {
        let sorted = ["0.9.9", "1.2.3", "1.2.10", "1.9.0", "1.10.0", "10.0.0"];
        let sorted = sorted.map(|text| Version::parse(text).unwrap());
        assert!(sorted.is_sorted_by(|a, b| a < b));
    }

    /// `of_this_build` would silently offer no updates with a key that cannot be read.
    #[test]
    fn the_project_has_two_keys_of_its_own() {
        assert_eq!(Source::new(KEYS).unwrap().keys.len(), 2);
        let key = |file: &'static str| file.lines().nth(1).unwrap();
        let [main, spare] = KEYS.map(key);
        assert_ne!(main, spare);
        for made_up in [
            include_str!("../tests/update/main.pub"),
            include_str!("../tests/update/spare.pub"),
        ] {
            assert!(![main, spare].contains(&key(made_up)));
        }
    }

    #[test]
    fn an_installer_that_has_changed_on_the_disk_is_not_started() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("installer");
        for changed in [&b"installex"[..], b"installe", b"installer!", b""] {
            fsutil::write(&path, changed).unwrap();
            let failed = hold_checked(&path, b"installer").unwrap_err();
            assert_eq!(failed.problem, Problem::UpdateNotGenuine);
        }
        fsutil::write(&path, b"installer").unwrap();
        hold_checked(&path, b"installer").unwrap();
    }
}
