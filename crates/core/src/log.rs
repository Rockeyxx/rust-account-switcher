//! The log. A user can post it in a bug report, so it accepts only fixed texts, numbers, error codes
//! and the names of programs that did not close. No name of an account and no folder can get in.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use time::OffsetDateTime;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

use crate::error::Error;
use crate::launcher;

/// At this size the log is renamed and a new one begins.
const MAX_BYTES: u64 = 1_000_000;

pub struct Log {
    folder: PathBuf,
    writing: Mutex<()>,
}

/// A detail of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail<'a> {
    Text(&'static str),
    Number(i64),
    /// File names of programs, such as `steam.exe`. An unusual one is left out.
    Programs(&'a [String]),
}

/// `installer/test.ps1` reads values up to this length, and only with these signs.
const LONGEST_VALUE: usize = 60;

fn programs(names: &[String]) -> String {
    let usual = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let mut text = String::new();
    for name in names {
        let name = match name.chars().all(usual) {
            true => name,
            false => "other",
        };
        if text.len() + 1 + name.len() <= LONGEST_VALUE {
            text += if text.is_empty() { "" } else { " " };
            text += name;
        }
    }
    text
}

impl Detail<'_> {
    /// The name of a launcher. The log gets it from the list of all launchers, and not the text
    /// that the caller has.
    pub fn launcher(key: &str) -> Self {
        let known = launcher::KEYS.into_iter().find(|k| *k == key);
        Self::Text(known.unwrap_or("other"))
    }
}

impl From<&Error> for Detail<'_> {
    /// Of an error of the system only its number, because the text can contain a folder name.
    fn from(error: &Error) -> Self {
        match error {
            Error::Problem(problem) => Self::Text(problem.code()),
            Error::Cancelled => Self::Text("Cancelled"),
            Error::Unexpected(_) => Self::Text("Unexpected"),
            Error::System { .. } => match error.os_code() {
                Some(code) => Self::Number(code.into()),
                None => Self::Text("System"),
            },
        }
    }
}

impl Log {
    /// `folder` is `Logs` in the folder of the app.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            writing: Mutex::new(()),
        }
    }

    /// Adds a line. A log that cannot be written never stops a job, so there is no error.
    pub fn write(
        &self,
        now: OffsetDateTime,
        what: &'static str,
        details: &[(&'static str, Detail)],
    ) {
        const TIME: &[BorrowedFormatItem<'_>] = format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
        );
        let now = now.to_offset(time::UtcOffset::UTC);
        let mut line = now.format(TIME).unwrap_or_default();
        let _ = write!(line, " {what}");
        for (name, detail) in details {
            let _ = match detail {
                Detail::Text(text) => write!(line, " {name}={text:?}"),
                Detail::Number(number) => write!(line, " {name}={number}"),
                Detail::Programs(names) => write!(line, " {name}={:?}", programs(names)),
            };
        }
        line.push('\n');
        let _one_at_a_time = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let _ = append(&self.folder, &line);
    }
}

fn append(folder: &Path, line: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = folder.join("raswitcher.log");
    let size = fs::metadata(&path).map_or(0, |m| m.len());
    if size > 0 && size + line.len() as u64 > MAX_BYTES {
        fs::rename(&path, folder.join("raswitcher.old.log"))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Problem;
    use std::io;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-12-22 06:00:01.25 UTC);

    fn read(folder: &Path, name: &str) -> String {
        fs::read_to_string(folder.join(name)).unwrap()
    }

    #[test]
    fn a_line_has_the_time_the_words_and_the_numbers() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::new(folder.path().join("Logs"));
        log.write(
            NOW,
            "switch",
            &[
                ("launcher", Detail::launcher("Riot Games")),
                ("seconds", Detail::Number(12)),
            ],
        );
        log.write(NOW, "end", &[]);
        assert_eq!(
            read(&folder.path().join("Logs"), "raswitcher.log"),
            "2026-12-22T06:00:01.250Z switch launcher=\"Riot Games\" seconds=12\n\
             2026-12-22T06:00:01.250Z end\n"
        );
    }

    #[test]
    fn programs_are_named_without_folders_and_unusual_names() {
        let named = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|name| (*name).into()).collect();
            programs(&names)
        };
        assert_eq!(
            named(&["RuntimeBroker.exe", "steam.exe"]),
            "RuntimeBroker.exe steam.exe"
        );
        assert_eq!(
            named(&[r"C:\Users\coyote\a.exe", "coyote's game.exe"]),
            "other other"
        );
        let many: Vec<String> = (10..30).map(|i| format!("program{i}.exe")).collect();
        assert_eq!(
            programs(&many),
            "program10.exe program11.exe program12.exe program13.exe"
        );
    }

    #[test]
    fn no_text_of_an_error_and_no_unknown_name_gets_in() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::new(folder.path());
        let system = |source| Error::System {
            tried: "read coyote's file".into(),
            source,
        };
        let errors = [
            system(io::Error::from_raw_os_error(5)),
            system(io::Error::other("coyote")),
            Error::unexpected("coyote"),
            Problem::ProgramOpen("coyote".into()).into(),
            Error::Cancelled,
        ];
        for error in &errors {
            log.write(NOW, "failed", &[("code", error.into())]);
        }
        log.write(NOW, "open", &[("launcher", Detail::launcher("coyote"))]);
        let text = read(folder.path(), "raswitcher.log");
        assert!(!text.contains("coyote"), "{text}");
        let ends: Vec<_> = text.lines().map(|l| &l[25..]).collect();
        assert_eq!(
            ends,
            [
                "failed code=5",
                "failed code=\"System\"",
                "failed code=\"Unexpected\"",
                "failed code=\"ProgramOpen\"",
                "failed code=\"Cancelled\"",
                "open launcher=\"other\"",
            ]
        );
    }

    #[test]
    fn a_full_log_is_renamed_and_the_older_one_goes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("raswitcher.log");
        fs::write(folder.path().join("raswitcher.old.log"), "oldest").unwrap();
        fs::write(&path, vec![b'a'; MAX_BYTES as usize - 10]).unwrap();
        Log::new(folder.path()).write(NOW, "start", &[]);
        assert!(read(folder.path(), "raswitcher.log").ends_with(" start\n"));
        assert_eq!(read(folder.path(), "raswitcher.log").lines().count(), 1);
        assert!(read(folder.path(), "raswitcher.old.log").starts_with("aaa"));
    }

    #[test]
    fn a_log_that_cannot_be_written_stops_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Logs");
        fs::write(&file, "a file where the folder should be").unwrap();
        Log::new(&file).write(NOW, "start", &[]);
    }
}
