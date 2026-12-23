//! The account pictures that are only on the internet. Each one is loaded once and kept.

use std::time::Duration;

use super::Jobs;
use crate::error::Result;
use crate::os::Request;
use crate::recipe::pictures::SERVERS;
use crate::vault::is_file_name;
use crate::{fsutil, picture};

const MAX_BYTES: u64 = 5 << 20;
const MAX_TIME: Duration = Duration::from_secs(10);

/// A picture that is not here yet, or that has another address by now.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Missing {
    pub launcher: String,
    pub account: String,
    /// The name for the files of the account.
    pub file: String,
    url: String,
}

impl Jobs {
    pub fn missing_pictures(&self) -> Result<Vec<Missing>> {
        let accounts = self.accounts.read()?;
        let all = accounts
            .launchers()
            .flat_map(|(launcher, saved)| saved.accounts.iter().map(move |a| (launcher, a)));
        let missing = all.filter(|(launcher, account)| {
            !account.picture_url.is_empty()
                && is_file_name(&account.file)
                && (account.picture_from != account.picture_url
                    || !self.picture(launcher, &account.file, false).exists())
        });
        let missing = missing.map(|(launcher, account)| Missing {
            launcher: launcher.into(),
            account: account.id.clone(),
            file: account.file.clone(),
            url: account.picture_url.clone(),
        });
        Ok(missing.collect())
    }

    /// Loads one picture and keeps it. No other thread waits during the download.
    ///
    /// Says no if nothing was kept, because nobody wants the picture any more: `is_wanted` says so,
    /// or the account is gone or has another picture by now.
    pub fn load_picture(&self, missing: &Missing, is_wanted: &dyn Fn() -> bool) -> Result<bool> {
        let bytes = self.system.get(&Request {
            url: &missing.url,
            hosts: &SERVERS,
            max_bytes: MAX_BYTES,
            max_time: MAX_TIME,
        });
        if !is_wanted() {
            return Ok(false);
        }
        let png = picture::from_bytes(&bytes?)?;
        // Who removes an account takes it out of the list first and deletes its files after that.
        self.accounts.change(|accounts| {
            let account = accounts.find_mut(&missing.launcher, &missing.account);
            let account =
                account.filter(|a| a.file == missing.file && a.picture_url == missing.url);
            let Some(account) = account else {
                return Ok(false);
            };
            let place = self.picture(&missing.launcher, &missing.file, false);
            // Jobs need the list as well, so this does not wait for another program.
            fsutil::write_now(&place, &png)?;
            account.picture_from.clone_from(&missing.url);
            Ok(true)
        })?
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use image::{ImageFormat, RgbImage};

    use super::*;
    use crate::launcher::{Known, Picture};
    use crate::os::fake::{Call, Fake};

    const FIRST: &str = "https://avatars.ubisoft.com/1/first.png";
    const SECOND: &str = "https://avatars.ubisoft.com/1/second.png";

    /// Coyote is saved, and the launcher has named the first address.
    struct Pc {
        jobs: Arc<Jobs>,
        system: Arc<Fake>,
        _root: tempfile::TempDir,
    }

    impl Pc {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let system = Arc::new(Fake::new(root.path()));
            let pc = Self {
                jobs: Arc::new(Jobs::new(root.path().join("app"), system.clone())),
                system,
                _root: root,
            };
            pc.save(FIRST);
            pc
        }

        /// The login was saved, and the picture is at this address.
        fn save(&self, url: &str) {
            save(&self.jobs, url);
        }

        fn place(&self) -> PathBuf {
            self.jobs.picture("Ubisoft", "f1", false)
        }

        fn load(&self) -> Result<bool> {
            let missing = self.jobs.missing_pictures().unwrap();
            self.jobs.load_picture(&missing[0], &|| true)
        }

        fn misses(&self) -> usize {
            self.jobs.missing_pictures().unwrap().len()
        }

        fn loaded_from(&self) -> String {
            let accounts = self.jobs.accounts.read().unwrap();
            let account = accounts.find("Ubisoft", "coyote");
            account.map_or(String::new(), |account| account.picture_from.clone())
        }
    }

    fn save(jobs: &Jobs, url: &str) {
        let known = Known {
            id: "coyote".into(),
            picture: (!url.is_empty()).then(|| Picture::Url(url.into())),
            ..Known::default()
        };
        let saved = |accounts: &mut crate::accounts::Accounts| {
            accounts.login_saved("Ubisoft", &known, "f1");
        };
        jobs.accounts.change(saved).unwrap();
    }

    fn png(side: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let picture = RgbImage::new(side, side);
        picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_picture_is_loaded_once_and_again_for_another_address() {
        let pc = Pc::new();
        pc.system.answer(FIRST, png(8));
        pc.system.answer(SECOND, png(9));
        assert!(pc.load().unwrap());
        assert_eq!(pc.loaded_from(), FIRST);
        let first = std::fs::read(pc.place()).unwrap();
        assert_eq!(image::image_dimensions(pc.place()).unwrap(), (256, 256));
        assert_eq!(pc.misses(), 0);

        // The launcher does not name the picture this time.
        pc.save("");
        assert_eq!(pc.misses(), 0);
        pc.save(SECOND);
        assert_eq!(pc.misses(), 1);
        assert_eq!(std::fs::read(pc.place()).unwrap(), first);
        assert!(pc.load().unwrap());
        assert_eq!((pc.loaded_from(), pc.misses()), (SECOND.into(), 0));

        std::fs::remove_file(pc.place()).unwrap();
        assert_eq!(pc.misses(), 1);
        assert_eq!(pc.system.asked(), [FIRST, SECOND]);
    }

    #[cfg(windows)]
    #[test]
    fn the_list_is_free_again_at_once_when_another_program_has_the_picture() {
        use std::os::windows::fs::OpenOptionsExt;
        let pc = Pc::new();
        pc.system.answer(FIRST, png(8));
        pc.system.answer(SECOND, png(9));
        assert!(pc.load().unwrap());
        pc.save(SECOND);
        let mut open = std::fs::File::options();
        let open = open.read(true).share_mode(0).open(pc.place()).unwrap();
        let begin = std::time::Instant::now();
        assert!(pc.load().is_err());
        assert!(begin.elapsed() < Duration::from_secs(2));
        assert_eq!((pc.loaded_from(), pc.misses()), (FIRST.into(), 1));
        drop(open);
        assert!(pc.load().unwrap());
    }

    #[test]
    fn what_cannot_be_used_is_not_kept() {
        for (url, answer) in [
            (FIRST, None),
            (FIRST, Some(b"<html>".to_vec())),
            (FIRST, Some(vec![0; MAX_BYTES as usize + 1])),
            ("https://example.com/1.png", Some(png(8))),
            ("http://avatars.ubisoft.com/1.png", Some(png(8))),
        ] {
            let pc = Pc::new();
            pc.save(url);
            if let Some(answer) = answer {
                pc.system.answer(url, answer);
            }
            assert!(pc.load().is_err(), "{url}");
            assert!(!pc.place().exists());
            assert_eq!((pc.loaded_from(), pc.misses()), (String::new(), 1));
        }
    }

    /// Each of these happens while the picture is on its way.
    #[test]
    fn a_picture_that_nobody_wants_any_more_is_not_kept() {
        type Change = fn(&Jobs);
        let changes: [(&str, Change); 2] = [
            ("removed", |jobs| {
                let remove = |accounts: &mut crate::accounts::Accounts| {
                    accounts.remove("Ubisoft", "coyote");
                };
                jobs.accounts.change(remove).unwrap();
            }),
            ("another address", |jobs| save(jobs, SECOND)),
        ];
        for (name, change) in changes {
            let pc = Pc::new();
            pc.system.answer(FIRST, png(8));
            let jobs = pc.jobs.clone();
            pc.system.before(Call::Get, move |_| {
                change(&jobs);
                Ok(())
            });
            assert!(!pc.load().unwrap(), "{name}");
            assert!(!pc.place().exists(), "{name}");
            assert_eq!(pc.loaded_from(), "", "{name}");
        }

        let pc = Pc::new();
        pc.system.answer(FIRST, png(8));
        let is_open = Arc::new(AtomicBool::new(true));
        let window = is_open.clone();
        pc.system.before(Call::Get, move |_| {
            window.store(false, Ordering::Relaxed);
            Ok(())
        });
        let missing = &pc.jobs.missing_pictures().unwrap()[0];
        let loaded = pc
            .jobs
            .load_picture(missing, &|| is_open.load(Ordering::Relaxed));
        assert!(!loaded.unwrap());
        assert_eq!((pc.place().exists(), pc.misses()), (false, 1));
    }
}
