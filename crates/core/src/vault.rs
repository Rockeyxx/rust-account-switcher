//! `Vault`: the encrypted copies of the logins of the 27 launchers, one file per account.
//!
//! Each file begins with its own random key, which only the same Windows user on the same PC can
//! open. The packed files of the login follow in pieces of 1 MB.

pub mod archive;
mod sealed;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use self::archive::Contents;
use self::sealed::{Opener, Sealer, Secret};
use crate::error::{Error, Problem, Result};
use crate::fsutil;
use crate::os::System;
use crate::paths::windows_file_name;

const MAGIC: &[u8; 5] = b"RASW\x01";
/// Windows makes about 200 bytes out of a key. More than this is no key.
const MAX_PROTECTED: usize = 1 << 16;

#[derive(Clone)]
pub struct Vault {
    folder: PathBuf,
    system: Arc<dyn System>,
}

impl Vault {
    /// `folder` is `Vault` in the folder of the app.
    pub fn new(folder: impl Into<PathBuf>, system: Arc<dyn System>) -> Self {
        Self {
            folder: folder.into(),
            system,
        }
    }

    /// An empty folder for the files of a login. It is deleted when the value is dropped.
    pub fn work_folder(&self) -> Result<WorkFolder> {
        let path = self.folder.join("work").join(random_name()?);
        fs::create_dir_all(&path).map_err(Error::system(|| "create a work folder"))?;
        Ok(WorkFolder(path))
    }

    /// Deletes what a job left behind that was ended. Only for the start of the app, while no job
    /// runs.
    pub fn empty_work(&self) -> Result<()> {
        fsutil::remove(&self.folder.join("work"))
    }

    /// Encrypts everything in `from` as the login `file` of this launcher. An older copy is
    /// replaced only after the new one could be opened.
    pub fn save(&self, launcher: &str, file: &str, from: &Path) -> Result<()> {
        let path = self.path(launcher, file)?;
        let new = path.with_extension("new");
        let saved = self.write(launcher, file, from, &new).and_then(|packed| {
            let tested = self.read(&new, launcher, file, archive::test);
            // Not `LoginUnusable`, because nothing is wrong with the login itself.
            if matches!(tested, Ok(tested) if tested == packed) {
                fsutil::retry(|| fs::rename(&new, &path))
                    .map_err(Error::system(|| "replace the copy of a login"))?;
                // Linux writes the new name to the disk with this. Windows does it by itself.
                if let Some(Ok(folder)) = path.parent().map(File::open) {
                    let _ = fsutil::sync(&folder);
                }
                Ok(())
            } else {
                Err(Error::unexpected("the new copy of a login is not complete"))
            }
        });
        if saved.is_err() {
            let _ = fs::remove_file(&new);
        }
        saved
    }

    /// Decrypts a login into a work folder. Fails with `LoginUnusable` if the copy is missing or
    /// damaged, or if Windows cannot open its key any more. The copy stays in any case.
    pub fn open(&self, launcher: &str, file: &str) -> Result<WorkFolder> {
        let folder = self.work_folder()?;
        let path = self.path(launcher, file)?;
        self.read(&path, launcher, file, |login| {
            archive::unpack(login, &folder.0)
        })?;
        Ok(folder)
    }

    /// Whether `open` would work, without writing anything. Fails with `LoginUnusable` as well.
    pub fn check(&self, launcher: &str, file: &str) -> Result<()> {
        let path = self.path(launcher, file)?;
        self.read(&path, launcher, file, archive::test)?;
        Ok(())
    }

    /// The files of a login with their sizes, and with `/` between the names. Like `check`, it writes
    /// nothing and fails with `LoginUnusable`.
    pub fn files(&self, launcher: &str, file: &str) -> Result<BTreeMap<String, u64>> {
        let path = self.path(launcher, file)?;
        self.read(&path, launcher, file, archive::files)
    }

    /// It is no error if there is no copy.
    pub fn remove(&self, launcher: &str, file: &str) -> Result<()> {
        fsutil::remove(&self.path(launcher, file)?)
    }

    fn path(&self, launcher: &str, file: &str) -> Result<PathBuf> {
        let launcher = windows_file_name(launcher, None);
        if launcher.is_empty() || !is_file_name(file) {
            return Err(Error::unexpected("not a name for a login"));
        }
        Ok(self.folder.join(launcher).join(file))
    }

    fn write(&self, launcher: &str, file: &str, from: &Path, to: &Path) -> Result<Contents> {
        let secret = Secret::new()?;
        let protected = self.system.protect(&secret.bytes())?;
        let write = || -> io::Result<Contents> {
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder)?;
            }
            let mut out = File::create(to)?;
            out.write_all(MAGIC)?;
            out.write_all(
                &u32::try_from(protected.len())
                    .map_err(io::Error::other)?
                    .to_le_bytes(),
            )?;
            out.write_all(&protected)?;
            let sealer = Sealer::new(out, &secret, &about(launcher, file));
            let (sealer, contents) = archive::pack(from, sealer)?;
            fsutil::sync(&sealer.finish()?)?;
            Ok(contents)
        };
        write().map_err(Error::system(|| "save a login"))
    }

    fn read<T>(
        &self,
        path: &Path,
        launcher: &str,
        file: &str,
        read: impl FnOnce(Opener<File>) -> io::Result<T>,
    ) -> Result<T> {
        let from = fsutil::retry(|| File::open(path)).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Problem::LoginUnusable.into(),
            _ => unusable_or_system(e),
        })?;
        let protected = read_header(&from).map_err(unusable_or_system)?;
        let secret = self.system.unprotect(&protected).ok();
        let secret = secret
            .and_then(|bytes| Secret::from_bytes(&bytes))
            .ok_or(Problem::LoginUnusable)?;
        Opener::new(from, &secret, &about(launcher, file))
            .and_then(read)
            .map_err(unusable_or_system)
    }
}

/// A copy with this text cannot take the place of another account's copy.
fn about(launcher: &str, file: &str) -> Vec<u8> {
    format!("RASwitcher login\0{launcher}\0{file}").into_bytes()
}

fn read_header(mut from: &File) -> io::Result<Vec<u8>> {
    let mut magic = [0; MAGIC.len()];
    let mut length = [0; 4];
    from.read_exact(&mut magic)?;
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if magic != *MAGIC || length > MAX_PROTECTED {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut protected = vec![0; length];
    from.read_exact(&mut protected)?;
    Ok(protected)
}

/// An error with a number comes from the system, for example because the disk is full. Without one,
/// the content itself is wrong.
fn unusable_or_system(error: io::Error) -> Error {
    if error.raw_os_error().is_none() {
        Problem::LoginUnusable.into()
    } else {
        Error::system(|| "open a login")(error)
    }
}

impl Secret {
    fn new() -> Result<Self> {
        let mut secret = Self {
            key: [0; 32],
            nonce: [0; 7],
        };
        random(&mut secret.key)?;
        random(&mut secret.nonce)?;
        Ok(secret)
    }

    fn bytes(&self) -> Vec<u8> {
        [&self.key[..], &self.nonce[..]].concat()
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (key, nonce) = bytes.split_first_chunk()?;
        Some(Self {
            key: *key,
            nonce: nonce.try_into().ok()?,
        })
    }
}

fn random(bytes: &mut [u8]) -> Result<()> {
    getrandom::fill(bytes).map_err(|_| Error::unexpected("the system has no random numbers"))
}

/// Whether this can be the name from [`random_name`]. `accounts.json` names the files of an account,
/// and somebody could have changed it.
pub fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A name for the files of an account.
pub fn random_name() -> Result<String> {
    let mut bytes = [0; 8];
    random(&mut bytes)?;
    Ok(format!("{:016x}", u64::from_le_bytes(bytes)))
}

/// A folder in `Vault\work` that is deleted when this value is dropped.
#[derive(Debug)]
pub struct WorkFolder(PathBuf);

impl WorkFolder {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        let _ = fsutil::remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{Call, Fake};
    use std::time::{Duration, SystemTime};

    const RIOT: &str = "Riot Games";

    struct Test {
        folder: tempfile::TempDir,
        system: Arc<Fake>,
        vault: Vault,
    }

    impl Test {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let system = Arc::new(Fake::new(folder.path()));
            Self {
                vault: Vault::new(folder.path().join("Vault"), system.clone()),
                system,
                folder,
            }
        }

        /// A login with this text in it.
        fn login(&self, text: &str) -> PathBuf {
            let folder = self.folder.path().join("login");
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("Config")).unwrap();
            fs::write(folder.join("Config/user.yaml"), text).unwrap();
            fs::write(folder.join("empty"), "").unwrap();
            folder
        }

        fn save(&self, file: &str, text: &str) -> Result<()> {
            self.vault.save(RIOT, file, &self.login(text))
        }

        fn text(&self, file: &str) -> Result<String> {
            let opened = self.vault.open(RIOT, file)?;
            Ok(fs::read_to_string(opened.path().join("Config/user.yaml")).unwrap())
        }

        fn copy(&self, file: &str) -> PathBuf {
            self.folder.path().join("Vault").join(RIOT).join(file)
        }

        fn work_is_empty(&self) -> bool {
            fs::read_dir(self.folder.path().join("Vault/work"))
                .map_or(true, |mut entries| entries.next().is_none())
        }
    }

    fn unusable<T: std::fmt::Debug>(result: Result<T>) -> bool {
        matches!(result, Err(Error::Problem(Problem::LoginUnusable)))
    }

    #[test]
    fn a_login_comes_back_and_the_file_does_not_show_it() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();
        test.vault.check(RIOT, "a1").unwrap();
        assert_eq!(test.text("a1").unwrap(), "coyote");
        let bytes = fs::read(test.copy("a1")).unwrap();
        for word in [&b"coyote"[..], b"user.yaml"] {
            assert!(!bytes.windows(word.len()).any(|w| w == word));
        }
        assert!(test.work_is_empty());
    }

    #[test]
    fn the_files_of_a_login_can_be_listed_without_unpacking_it() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();
        let files = test.vault.files(RIOT, "a1").unwrap();
        let expected = [("Config/user.yaml".to_owned(), 6), ("empty".to_owned(), 0)];
        assert_eq!(files, expected.into());
        assert!(test.work_is_empty());

        assert!(unusable(test.vault.files(RIOT, "b2")));
        fs::write(test.copy("a1"), "damaged").unwrap();
        assert!(unusable(test.vault.files(RIOT, "a1")));
    }

    #[test]
    fn the_times_come_back_exactly() {
        let test = Test::new();
        let login = test.login("coyote");
        // Windows counts in steps of 100 nanoseconds.
        let time = SystemTime::UNIX_EPOCH + Duration::new(1_766_383_200, 987_654_300);
        for (name, time) in [
            ("Config/user.yaml", time),
            ("empty", time + Duration::from_nanos(100)),
        ] {
            let file = File::options().write(true).open(login.join(name)).unwrap();
            file.set_modified(time).unwrap();
        }
        test.vault.save(RIOT, "a1", &login).unwrap();
        let opened = test.vault.open(RIOT, "a1").unwrap();
        let of = |name| {
            fs::metadata(opened.path().join(name))
                .unwrap()
                .modified()
                .unwrap()
        };
        assert_eq!(of("Config/user.yaml"), time);
        assert_eq!(of("empty"), time + Duration::from_nanos(100));
    }

    #[test]
    fn a_login_can_be_larger_than_a_piece() {
        let test = Test::new();
        let login = test.login("coyote");
        // Random bytes do not get smaller when they are packed.
        let mut large = vec![0; 1_100_000];
        random(&mut large).unwrap();
        fs::write(login.join("large"), &large).unwrap();
        test.vault.save(RIOT, "a1", &login).unwrap();
        let opened = test.vault.open(RIOT, "a1").unwrap();
        assert!(fs::read(opened.path().join("large")).unwrap() == large);
    }

    #[test]
    fn two_copies_of_one_login_have_nothing_in_common() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();
        let first = fs::read(test.copy("a1")).unwrap();
        test.save("a1", "coyote").unwrap();
        let second = fs::read(test.copy("a1")).unwrap();
        let start = first.len() - 32;
        assert_ne!(first[start..], second[second.len() - 32..]);
    }

    #[test]
    fn a_missing_or_damaged_copy_cannot_be_used() {
        let test = Test::new();
        assert!(unusable(test.vault.check(RIOT, "a1")));
        assert!(unusable(test.text("a1")));

        test.save("a1", "coyote").unwrap();
        let good = fs::read(test.copy("a1")).unwrap();
        for (what, damaged) in [
            ("empty", vec![]),
            ("another file", b"some text that is long enough".to_vec()),
            ("cut in the header", good[..7].to_vec()),
            ("cut in the login", good[..good.len() - 1].to_vec()),
            ("longer", [&good[..], b"x"].concat()),
            ("a huge key", [&good[..5], &[0xff; 4], &good[9..]].concat()),
        ] {
            fs::write(test.copy("a1"), &damaged).unwrap();
            assert!(unusable(test.vault.check(RIOT, "a1")), "{what}");
            assert!(unusable(test.text("a1")), "{what}");
            assert_eq!(fs::read(test.copy("a1")).unwrap(), damaged, "it stays");
        }
        for place in (0..good.len()).step_by(3) {
            let mut damaged = good.clone();
            damaged[place] ^= 0x10;
            fs::write(test.copy("a1"), damaged).unwrap();
            assert!(unusable(test.vault.check(RIOT, "a1")), "byte {place}");
        }
        assert!(test.work_is_empty());
    }

    #[test]
    fn a_copy_belongs_to_its_account_and_its_windows() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();
        fs::copy(test.copy("a1"), test.copy("b2")).unwrap();
        assert!(unusable(test.vault.check(RIOT, "b2")));
        test.vault.check(RIOT, "a1").unwrap();
        test.system.reinstall_windows();
        assert!(unusable(test.vault.check(RIOT, "a1")));
        assert!(test.copy("a1").exists());
    }

    #[test]
    fn a_failed_save_keeps_the_older_copy() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();

        test.system.fail(Call::Protect, 1, 5);
        assert!(test.save("a1", "new").is_err());
        // The new copy cannot be opened for the test.
        test.system.fail(Call::Unprotect, 1, 5);
        assert!(matches!(test.save("a1", "new"), Err(Error::Unexpected(_))));
        assert!(
            test.vault
                .save(RIOT, "a1", &test.folder.path().join("missing"))
                .is_err()
        );
        assert_eq!(test.text("a1").unwrap(), "coyote");
        assert!(!test.copy("a1").with_extension("new").exists());

        test.save("a1", "new").unwrap();
        assert_eq!(test.text("a1").unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_a_login_is_not_followed() {
        let test = Test::new();
        let login = test.login("coyote");
        std::os::unix::fs::symlink("/etc/hostname", login.join("link")).unwrap();
        assert!(test.vault.save(RIOT, "a1", &login).is_err());
        assert!(!test.copy("a1").exists());
    }

    #[test]
    fn a_name_cannot_lead_out_of_the_folder() {
        let test = Test::new();
        let login = test.login("coyote");
        for file in [
            "", ".", "..", "../a1", "a/b", r"a\b", "a.new", "C:a", "\u{e9}",
        ] {
            assert!(test.vault.save(RIOT, file, &login).is_err(), "{file:?}");
            assert!(test.vault.remove(RIOT, file).is_err(), "{file:?}");
        }
        assert!(test.vault.save("..", "a1", &login).is_err());
        test.vault
            .save("Arena Breakout: Infinite", "a1", &login)
            .unwrap();
        test.vault.check("Arena Breakout: Infinite", "a1").unwrap();
    }

    #[test]
    fn a_removed_copy_and_old_work_folders_are_gone() {
        let test = Test::new();
        test.save("a1", "coyote").unwrap();
        test.vault.remove(RIOT, "a1").unwrap();
        test.vault.remove(RIOT, "a1").unwrap();
        assert!(!test.copy("a1").exists());

        test.vault.empty_work().unwrap();
        let left_behind = test.vault.work_folder().unwrap();
        fs::write(left_behind.path().join("login"), "coyote").unwrap();
        std::mem::forget(left_behind);
        test.vault.empty_work().unwrap();
        assert!(test.work_is_empty());
    }
}
