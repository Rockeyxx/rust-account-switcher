//! What every launcher can do. `Steam`, `Recipe`, `Xbox` and `Store` are the four kinds, and
//! `switch.rs` calls these functions in the order of the six steps.
//!
//! What `switch.rs` relies on:
//!
//! - Only `write` and `finish` change the login, and `save_current` writes at most the app's own ID
//!   file. `close` only ends programs, so a service such as
//!   `GamingServices` is stopped in `write`, when the note of the job is already on the disk.
//! - `write` with an account always leads to a complete login, whatever is there before: another
//!   login, half of one, or nothing. `write(None)` does the same for an empty login.
//! - `write` first deletes what `signed_in` reads the ID from, such as the app's own ID file, and
//!   writes it last, after all other files, registry values and credentials. Then a login that is
//!   only half there has no name. Otherwise it could be saved over the good copy of another account,
//!   and after a crash the app could take it for the earlier account and leave it as it is.
//! - If the ID stands in a folder with several files, `write` can copy the folder next to the old
//!   one and rename it at the end. A launcher that cannot write the ID last in any way returns true
//!   from `can_name_half_a_login`. After a crash the app then always asks if it was used.
//! - `write` gives each file the time that it had when it was saved, or `used_since` would take the
//!   app's own work for a use of the launcher.
//! - No function keeps a file of the launcher open when it returns, or the launcher could not use it.
//! - After an error or a crash in one function, every other one can still be called.
//! - `switch.rs` itself checks with `is_open` that the launcher stays closed while it writes, asks
//!   about `SignedInUnreadable`, and puts the previous account back.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::accounts::Account;
use crate::error::{Error, Problem, Result};
use crate::journal::{Before, Note};

/// The keys of all launchers: Steam and the 27 others as `Platforms.json` names them, Xbox and the
/// Store.
pub const KEYS: [&str; 30] = [
    "Albion Online",
    "Arena Breakout: Infinite",
    "BattleNet",
    "Delta Force",
    "Discord",
    "Discord Canary",
    "Discord PTB",
    "EA Desktop",
    "Epic Games",
    "Epic Games (Legacy)",
    "Escape from Tarkov",
    "GOG Galaxy",
    "GeForce Now",
    "Jagex",
    "Magic Arena",
    "Meta Horizon Link",
    "OBS Studio",
    "Oculus",
    "Origin",
    "PS Remote Play",
    "Riot Games",
    "Roblox",
    "Rockstar",
    "Spotify (Windows Store)",
    "Steam",
    "Telegram Desktop",
    "Ubisoft",
    "WhatsApp (Microsoft Store)",
    "Xbox",
    "Microsoft Store",
];

pub trait Launcher {
    /// The name in `Platforms.json`, or `Xbox` or `Microsoft Store`. The app's files use it.
    fn key(&self) -> &str;

    /// The launcher's program and folder, or nothing if it is not on this PC.
    fn find(&self) -> Option<Found>;

    /// The accounts that Steam or Windows knows. Empty for the 27 launchers.
    fn accounts(&self) -> Result<Vec<Known>>;

    fn signed_in(&self) -> Result<SignedIn>;

    /// Whether a file is missing that the saved copy of the signed-in account has. Then the launcher
    /// has signed out by itself, although `signed_in` still finds a name. `switch.rs` saves nothing
    /// then, and goes on as if nobody was signed in.
    fn has_signed_out(&self, _saved: &Account) -> Result<bool> {
        Ok(false)
    }

    /// Whether one of its programs runs for this Windows user.
    fn is_open(&self) -> Result<bool>;

    /// Whether the app can write an empty login. It cannot for the Store, so the user signs out there
    /// by hand.
    fn can_sign_out(&self) -> bool {
        true
    }

    /// Whether the way back changes nothing if `signed_in` names the previous account. The Xbox app
    /// and the Store need a Windows service for each change, and a game can need it at that moment.
    fn stays_if_signed_in(&self) -> bool {
        false
    }

    /// Whether the launcher has to be closed before its new login can be saved after "I'm signed
    /// in". Then `new_sign_in` has to leave the sign-in to the user's word.
    fn closes_before_save(&self) -> bool {
        false
    }

    /// Whether `signed_in` could name an account whose login `write` has written only by half, because
    /// the ID cannot be written last. After a crash the app then does not believe that the earlier
    /// account is signed in again, and asks.
    fn can_name_half_a_login(&self) -> bool {
        false
    }

    /// Steam only: brings the end dates of the saved accounts up to date.
    fn refresh(&self, _saved: &mut Vec<Account>) -> Result<()> {
        Ok(())
    }

    /// Steam only: what can be seen of a saved login right now.
    fn login_now(&self, _account: &Account) -> Result<LoginNow> {
        Ok(LoginNow::default())
    }

    /// Step 1. Fails with the problem that would stop the job later, while nothing has changed yet:
    /// a running game, a launcher that is open for another Windows user, a full disk, or a saved
    /// login of the target that cannot be used. Without a target the job writes an empty login.
    fn check(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()>;

    /// Step 2. Ends the launcher's programs.
    fn close(&mut self, job: &Job<'_>) -> Result<()>;

    /// Step 3, and again after a sign-in. Copies the login of the signed-in account into `Vault`
    /// under the name `into.file`, and says whose login it is. Steam, Xbox and the Store copy
    /// nothing.
    ///
    /// `into.id` is the ID that `signed_in` has just named. If the login turns out to belong to
    /// another ID, this fails before it replaces the saved copy. For a launcher whose ID the app
    /// makes itself, `into.id` can be the ID of the saved account that the user was asked to sign in
    /// to. It is written before the login is saved. An empty ID means that the launcher has to make
    /// a new one.
    fn save_current(&mut self, into: &Account, saving: Saving, job: &Job<'_>) -> Result<Known>;

    /// What the note of the job keeps of the state before the first change, such as registry
    /// values. Called right before `write`, while the launcher is closed. If the user signs out by
    /// hand, it is called before that instead, and the launcher can be open.
    fn before(&self) -> Result<Before>;

    /// Step 4. Writes the login of the target, or an empty one if there is none. Also puts the
    /// previous account back.
    fn write(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()>;

    /// Step 5. `quietly` means without Steam's window, for a renewal.
    fn start(&mut self, quietly: bool, job: &Job<'_>) -> Result<()>;

    /// The account that has signed in since the job began. The 27 launchers never know. While a job
    /// waits for a sign-in, it asks once a second. A launcher that sees what the user does shows the
    /// next step on the display.
    fn new_sign_in(&mut self, job: &Job<'_>) -> Result<Option<Known>>;

    /// Step 6. Waits until the launcher shows the account, but no longer than its limit.
    fn confirm(&mut self, target: &Account, job: &Job<'_>) -> Result<Confirmation>;

    /// Steam only: starts the game with this number. It runs with the account that is signed in, so
    /// this comes only after a confirmed switch.
    fn start_game(&mut self, _number: u32) -> Result<()> {
        Err(Error::unexpected("this launcher starts no games"))
    }

    /// Ends the job, however it went: starts a service that is still stopped, and deletes files that
    /// were moved aside. The next start of the app calls it as well if the app was ended in between.
    /// It is no error if there is nothing to do.
    ///
    /// `settled` is false if the previous account could not be put back. The user can try that
    /// again, so files that were moved aside have to stay.
    fn finish(&mut self, _settled: bool) -> Result<()> {
        Ok(())
    }

    /// Whether somebody may have used the launcher since this note was written: it is open, one of
    /// its login files is newer than the note, or a registry value is neither the old nor the new
    /// one. What `write` itself has changed for `note.target` does not count.
    fn used_since(&self, note: &Note) -> Result<bool>;

    /// Deletes the saved login of a removed account.
    fn forget(&mut self, account: &Account) -> Result<Forgotten>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub program: PathBuf,
    pub folder: PathBuf,
}

/// An account as the launcher itself describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub id: String,
    /// Xbox only: the ID of the Microsoft account.
    pub puid: String,
    pub login: String,
    pub name: String,
    pub picture: Option<Picture>,
    /// Steam only: the user has signed in without "Remember me", so the login lasts only 30 days.
    pub not_remembered: bool,
    /// Steam only.
    pub offline: Option<Offline>,
}

/// What Steam's list says about the offline mode of an account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offline {
    /// Steam starts without signing in to its servers.
    pub wanted: bool,
    /// It does that without asking at each start.
    pub without_question: bool,
}

/// How the user wants to start an account, besides the usual way. Only Steam knows these wishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wish {
    Appear(Status),
    OfflineMode,
    /// Starts the game with this number after the account is confirmed.
    Game(u32),
}

/// What friends see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Online,
    Away,
    Invisible,
}

/// How the launcher has to start the account that a job sets. Only Steam looks at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Online, and with the status that the account had last.
    Usual,
    Wish(Wish),
    /// On the way back: in offline mode if it was before. Nothing if an older note does not say it.
    AsBefore(Option<Offline>),
}

/// What Steam's files say about a saved login while a renewal runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoginNow {
    /// Checksum of its entry in `local.vdf`. Nothing if there is none or it cannot be read.
    pub entry: Option<u32>,
    /// The end date that Steam has logged since the app has started it.
    pub ends: Option<OffsetDateTime>,
}

/// Where the launcher keeps the picture of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    File(PathBuf),
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignedIn {
    Nobody,
    Account(Known),
    /// Somebody whose account has no ID yet, because the app itself makes the ID for this launcher.
    /// `save_current` makes one.
    New,
    /// Somebody, but the app cannot read who it is.
    Unreadable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forgotten {
    Gone,
    /// Steam only: it is open, and would write the account into its files again. The account keeps
    /// `removed_at` until Steam is closed.
    WhenClosed,
}

/// When a login is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saving {
    /// Step 3. Every file that the saved copy of this account has is required.
    BeforeSwitch,
    /// The user has just signed in. A file that only the older copy has may be missing.
    AfterSignIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Confirmed,
    /// The launcher did not accept the login, and the user has to sign in again.
    Refused,
    /// The launcher is open, but it did not show the account in time.
    NotConfirmed,
}

/// The job that a launcher works for.
pub struct Job<'a> {
    pub started: OffsetDateTime,
    pub how: How,
    pub answers: &'a Answers,
    pub progress: &'a dyn Progress,
}

/// What the display shows, and what the user has pressed on it.
pub trait Progress {
    fn step(&self, step: Step);
    /// A renewal has reached the account with this ID.
    fn account(&self, _id: &str) {}
    /// Whether the user has pressed Cancel. Only `WaitingForUpdate` and the steps that wait for a
    /// sign-in ask for it. `close` then fails with [`Error::Cancelled`](crate::error::Error).
    fn cancelled(&self) -> bool;
    /// Whether the user has pressed "I'm signed in" since the last call.
    fn says_signed_in(&self) -> bool;
}

/// The step on the display. `texts.rs` of the app holds the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Checking,
    WaitingForUpdate,
    Closing,
    Saving,
    Writing,
    Starting,
    Confirming,
    WaitingForSignIn,
    /// The same step, after the user has said that they are signed in, but there is no login.
    NoLoginYet,
    /// The user has to sign out in the launcher first, because the app cannot do it.
    WaitingForSignOut,
    /// Xbox and the Store only: the user has done their part. The Xbox app loads the new account, or
    /// the app protects the Xbox profile after a sign-in to the Store.
    FinishingSignIn,
    /// The previous account is put back after a failure, a renewal or Cancel.
    GoingBack,
}

impl Step {
    /// The word for the log.
    pub fn code(self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::WaitingForUpdate => "WaitingForUpdate",
            Self::Closing => "Closing",
            Self::Saving => "Saving",
            Self::Writing => "Writing",
            Self::Starting => "Starting",
            Self::Confirming => "Confirming",
            Self::WaitingForSignIn => "WaitingForSignIn",
            Self::NoLoginYet => "NoLoginYet",
            Self::WaitingForSignOut => "WaitingForSignOut",
            Self::FinishingSignIn => "FinishingSignIn",
            Self::GoingBack => "GoingBack",
        }
    }
}

/// The problems that the user has seen and wants to go on with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers(Vec<Problem>);

impl Answers {
    pub fn agree(&mut self, problem: Problem) {
        if !self.0.contains(&problem) {
            self.0.push(problem);
        }
    }

    pub fn agreed(&self, problem: &Problem) -> bool {
        self.0.contains(problem)
    }

    /// Goes on if the user has agreed to exactly this problem, and otherwise stops with it.
    pub fn ask(&self, problem: Problem) -> Result<()> {
        if self.agreed(&problem) {
            Ok(())
        } else {
            Err(problem.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn an_answer_counts_only_for_the_problem_it_was_given_to() {
        let mut answers = Answers::default();
        let fortnite = Problem::ProgramOpen("Fortnite".into());
        assert!(matches!(
            answers.ask(fortnite.clone()),
            Err(Error::Problem(Problem::ProgramOpen(_)))
        ));
        answers.agree(fortnite.clone());
        assert!(answers.ask(fortnite).is_ok());
        assert!(answers.ask(Problem::ProgramOpen("Other".into())).is_err());
        assert!(answers.ask(Problem::GameRuns).is_err());
    }
}
