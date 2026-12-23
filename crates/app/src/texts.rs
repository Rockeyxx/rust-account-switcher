//! All texts that do not stand in a `.slint` file.

use raswitcher_core::{
    APP_NAME,
    error::Problem,
    launcher::{Confirmation, Step},
    steam::renew::Early,
};
use time::{Date, macros::format_description};

use crate::{
    update::{self, Version},
    views::{Kind, Launcher, Life, RENEWABLE},
    worker::{NewLogin, Task},
};

/// "1 login", "2 logins".
pub fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// "Steam's", "Epic Games'".
fn whose(name: &str) -> String {
    format!("{name}{}", if name.ends_with('s') { "'" } else { "'s" })
}

/// The days that a login lasts, as they stand in the list.
pub fn days(life: Life) -> String {
    match life {
        Life::None => String::new(),
        Life::Days(0) => "Last day".into(),
        Life::Days(1) => "1 day".into(),
        Life::Days(days) => format!("{days} days"),
        Life::Ended => "Expired".into(),
        Life::Unknown => "Unknown".into(),
    }
}

pub fn renew(logins: usize) -> String {
    format!("Renew {}", plural(logins, "login"))
}

pub const CLEAR: &str = "Clear";
pub const CLEAR_CONFIRM: &str = "Yes, clear all counts";
pub const SIGNED_IN_NOW: &str = "Signed in now";

pub fn seconds(value: f64) -> String {
    format!("{value:.1} seconds")
}

pub fn stats_summary(
    total: u64,
    since: Option<Date>,
    clock: &dyn raswitcher_core::os::Clock,
) -> String {
    let word = if total == 1 { "switch" } else { "switches" };
    let today = clock.now().date();
    let when = match since {
        Some(date) if date != today && date.year() != today.year() => date
            .format(format_description!(
                "[day padding:none] [month repr:long] [year]"
            ))
            .unwrap_or_default(),
        Some(date) if date != today => date
            .format(format_description!("[day padding:none] [month repr:long]"))
            .unwrap_or_default(),
        _ => "today".into(),
    };
    format!("{total} {word} since {when}. Counted on this PC and sent nowhere.")
}

/// The main button. A login that has ended needs a new sign-in.
pub fn switch_to(name: &str, life: Life) -> String {
    let action = if life == Life::Ended {
        "Sign in to"
    } else {
        "Switch to"
    };
    format!("{action} {name}")
}

/// The main button during a job.
pub fn busy(task: &Task) -> &'static str {
    match task {
        Task::Switch(_, _) | Task::SignIn(_) => "Switching",
        Task::Add => "Adding",
        Task::Renew(_) => "Renewing",
        Task::Open(_) => "Starting",
        Task::Remove(_) => "Removing",
        Task::PutBack(_) | Task::LeaveIt => "Going back",
        Task::Update(_) => "Updating",
        Task::Import(_) => "Importing",
    }
}

pub const NEW_ACCOUNT: &str = "New account";
/// A job of the user waits for the end of an automatic renewal.
pub const RENEWAL_FIRST: &str = "Finishing a Steam renewal first";

/// The names that a step or a problem speaks of.
#[derive(Clone, Copy, Debug)]
pub struct Names<'a> {
    pub launcher: &'a Launcher,
    /// The account that is signed in.
    pub active: Option<&'a str>,
    /// The account that the job works on.
    pub target: Option<&'a str>,
}

/// The line on the display while a job runs.
pub fn step(step: Step, task: &Task, names: Names) -> String {
    let launcher = names.launcher.name.as_str();
    let signs_in = matches!(task, Task::SignIn(_) | Task::Add);
    if let (Task::Renew(_), Step::Closing | Step::Writing | Step::Starting) = (task, step) {
        return format!("Renewing: opening {launcher}");
    }
    match step {
        Step::Checking => "Checking what is open".into(),
        Step::WaitingForUpdate => format!("Waiting for {} update", whose(launcher)),
        Step::Closing => format!("Closing {launcher}"),
        Step::Saving => match names.active {
            Some(active) if !signs_in => format!("Saving {} login", whose(active)),
            _ => "Saving the login".into(),
        },
        Step::Writing if signs_in && names.launcher.kind == Kind::Xbox => {
            "Signing out in the Xbox app".into()
        }
        Step::Writing => match names.target {
            Some(target) => format!("Setting {target}"),
            None => "Clearing the login".into(),
        },
        Step::Starting if signs_in && names.launcher.kind == Kind::Xbox => {
            "Opening the Xbox app".into()
        }
        Step::Starting if signs_in && names.launcher.kind == Kind::Store => {
            "Opening the Microsoft Store".into()
        }
        Step::Starting if signs_in => format!("Opening {} sign-in window", whose(launcher)),
        Step::Starting => format!("Starting {launcher}"),
        Step::Confirming if matches!(task, Task::Renew(_)) => {
            "Renewing: waiting for the new date".into()
        }
        Step::Confirming if names.launcher.kind.shows_sign_in() => "Checking the sign-in".into(),
        Step::Confirming => "Checking the account".into(),
        Step::WaitingForSignIn if names.launcher.kind == Kind::Xbox => match names.target {
            Some(target) => format!("Sign in to {target} in the Xbox app"),
            None => "Sign in with the new account in the Xbox app".into(),
        },
        Step::WaitingForSignIn if names.launcher.kind == Kind::Store => {
            let who = names.target.unwrap_or("the new account");
            format!("Step 2 of 3: Now sign in to {who}")
        }
        Step::WaitingForSignIn if *task == Task::Add => {
            format!(
                "Sign in to the new account in {} own window",
                whose(launcher)
            )
        }
        Step::WaitingForSignIn => "Waiting for you to sign in".into(),
        Step::NoLoginYet => format!("{APP_NAME} finds no login yet. Finish the sign-in first."),
        // The app cannot sign out of the Store, so the user does that there.
        Step::WaitingForSignOut => "Step 1 of 3: Sign out in the Store".into(),
        Step::FinishingSignIn if names.launcher.kind == Kind::Store => {
            "Step 3 of 3: Keeping your Xbox account signed in".into()
        }
        Step::FinishingSignIn => "The Xbox app is loading the account".into(),
        Step::GoingBack => match names.active {
            Some(active) => format!("Going back to {active}"),
            None => format!("Going back to {launcher} without an account"),
        },
    }
}

/// The line below the account after a switch.
pub fn switched(launcher: &Launcher, confirmation: Confirmation, seconds: &str) -> String {
    let name = &launcher.name;
    match confirmation {
        Confirmation::Confirmed if launcher.kind.shows_sign_in() => {
            format!("Signed in to {name} in {seconds} seconds")
        }
        Confirmation::Confirmed => {
            format!("{name} switched to this account in {seconds} seconds")
        }
        Confirmation::NotConfirmed => {
            format!("{name} is still starting. The account is not confirmed yet.")
        }
        Confirmation::Refused => format!("{name} needs a new sign-in for this account."),
    }
}

/// One text for a screen reader, with a full stop after each part that has no end of its own.
pub fn spoken(parts: [&str; 3]) -> String {
    let parts = parts.iter().map(|part| part.trim());
    let whole = parts.filter(|part| !part.is_empty()).map(|part| {
        let has_end = part.ends_with(['.', '?', '!', '…']);
        format!("{part}{}", if has_end { "" } else { "." })
    });
    whole.collect::<Vec<_>>().join(" ")
}

/// The name of a launcher in the list on the left, where the longest ones do not fit.
pub fn short_name(name: &str) -> &str {
    match name {
        "Arena Breakout: Infinite" => "Arena Breakout",
        "Epic Games (Legacy)" => "Epic (Legacy)",
        "Escape from Tarkov" => "Tarkov",
        "Meta Horizon Link" => "Horizon Link",
        "Telegram Desktop" => "Telegram",
        name => name,
    }
}

/// Steam does not say whether it runs in offline mode.
pub fn in_offline_mode(launcher: &str) -> String {
    format!("{launcher} starts in offline mode with this account.")
}

/// After a switch that should start a game.
pub fn with_game(
    launcher: &Launcher,
    confirmation: Confirmation,
    started: bool,
    seconds: &str,
) -> String {
    match confirmation {
        Confirmation::Confirmed if started => {
            format!(
                "{}. The game starts now.",
                switched(launcher, confirmation, seconds)
            )
        }
        Confirmation::Confirmed => format!(
            "{}, but the game did not start.",
            switched(launcher, confirmation, seconds)
        ),
        _ => format!(
            "{} has not confirmed the account, so the game was not started.",
            launcher.name
        ),
    }
}

/// After a sign-in in place of a switch that should start a game.
pub fn without_game(note: Option<String>) -> String {
    let text = "The game was not started.";
    note.map_or_else(
        || text.into(),
        |note| format!("{}. {text}", note.trim_end_matches('.')),
    )
}

pub fn link_copied(name: &str) -> String {
    format!("The profile link of {name} was copied")
}

pub fn id_copied(name: &str) -> String {
    format!("The Steam ID of {name} was copied")
}

/// Follows the question about a login that cannot be used, if the menu of Steam has started the job.
pub const WISH_DOES_NOT_COUNT: &str = "Your choice in the menu does not count for the sign-in.";

/// The line after a renewal, with the names of the logins that were long enough, that Steam did not
/// renew (`failed`) and that have ended (`refused`).
pub fn renewed(
    launcher: &str,
    count: usize,
    not_needed: &[&str],
    until: Date,
    failed: &[&str],
    refused: &[&str],
    early: Option<Early>,
) -> String {
    let mut parts = vec![];
    if count > 0 {
        parts.push(format!("{} renewed.", plural(count, "login")));
    }
    if !not_needed.is_empty() {
        let names = not_needed.join(", ");
        parts.push(format!("{names} did not need a renewal."));
    }
    match count + not_needed.len() {
        0 => {}
        1 => parts.push(format!("It lasts until {}.", date(until))),
        _ => parts.push(format!("They last until {}.", date(until))),
    }
    if !failed.is_empty() {
        parts.push(format!("{launcher} did not renew {}.", failed.join(", ")));
    }
    if !refused.is_empty() {
        let need = if refused.len() == 1 { "needs" } else { "need" };
        parts.push(format!("{} {need} a new sign-in.", refused.join(", ")));
    }
    match early {
        Some(Early::NotConfirmed) => parts.push(format!(
            "{launcher} did not sign in in time. Try again later."
        )),
        Some(Early::Cancelled) => parts.push("The renewal was cancelled.".into()),
        None => {}
    }
    parts.join(" ")
}

/// "21 July 2027"
fn date(date: Date) -> String {
    let form = format_description!("[day padding:none] [month repr:long] [year]");
    date.format(form).unwrap_or_default()
}

/// The line after a sign-in. `wanted` is the account that the user was asked for, if they have
/// signed in to another one.
pub fn signed_in(launcher: &str, login: &NewLogin, name: &str, wanted: Option<&str>) -> String {
    let mut text = match wanted {
        Some(wanted) => {
            format!("You signed in to {name}, not to {wanted}. {wanted} still needs a sign-in.")
        }
        None if login.is_new => String::new(),
        None => format!("Signed in to {launcher}. The new login is saved."),
    };
    if login.not_remembered {
        let space = if text.is_empty() { "" } else { " " };
        text += &format!("{space}Without “Remember me” this login lasts only 30 days.");
    }
    text
}

/// The line after an interrupted job, with the account from before it.
pub fn put_back(previous: Option<&str>) -> String {
    let now = signed_in_again(previous);
    format!("The last switch was interrupted. {now}")
}

/// "21 July"
fn day_and_month(date: Date) -> String {
    let form = format_description!("[day padding:none] [month repr:long]");
    date.format(form).unwrap_or_default()
}

/// The content of a Windows notification, ready to be turned into toast XML.
/// Names and mail addresses stay unescaped and uncut here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeText {
    pub title: String,
    pub body: String,
    /// Label of the primary button. `None` when renewing cannot help (for example, when Steam
    /// refused the login).
    pub action: Option<String>,
    /// Label of the button that only closes the notification.
    pub dismiss: &'static str,
}

/// One Steam login that belongs in a warning notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DueLogin<'a> {
    pub name: &'a str,
    pub when: LoginDue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginDue {
    /// Full days left and the last day of the login.
    Days { days: u32, until: Date },
    /// Steam's log has no end date for this login yet.
    Unknown,
}

/// Text for the daily notification about Steam logins that are due for renewal.
/// Returns `None` when `logins` is empty.
pub fn due_logins_notice(logins: &[DueLogin<'_>]) -> Option<NoticeText> {
    match logins {
        [] => None,
        [only] => {
            let (title, body) = match only.when {
                LoginDue::Days { days: 0, .. } => (
                    format!("{}: last day", only.name),
                    "Renew this Steam login today, or you will have to sign in again.".into(),
                ),
                LoginDue::Days { days, until } => (
                    format!("{}: {} left", only.name, plural(days as usize, "day")),
                    format!(
                        "Renew this Steam login before {}, or you will have to sign in again.",
                        day_and_month(until)
                    ),
                ),
                LoginDue::Unknown => (
                    format!("{}: end date unknown", only.name),
                    "Renew this Steam login to check how long it lasts.".into(),
                ),
            };
            Some(NoticeText {
                title,
                body,
                action: Some("Renew now".into()),
                dismiss: "Later",
            })
        }
        many => {
            let has_unknown = many.iter().any(|login| login.when == LoginDue::Unknown);
            let title = if has_unknown {
                format!("{} Steam logins may end soon", many.len())
            } else {
                format!("{} Steam logins end soon", many.len())
            };
            let parts: Vec<String> = many
                .iter()
                .map(|login| match login.when {
                    LoginDue::Days { days: 0, .. } => format!("{} today", login.name),
                    LoginDue::Days { days, .. } => {
                        format!("{} in {}", login.name, plural(days as usize, "day"))
                    }
                    LoginDue::Unknown => format!("{} (unknown)", login.name),
                })
                .collect();
            let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
            let action = if many.len() == 2 {
                "Renew both".into()
            } else {
                format!("Renew all {}", many.len())
            };
            Some(NoticeText {
                title,
                body: format!("{}.", listed(&refs)),
                action: Some(action),
                dismiss: "Later",
            })
        }
    }
}

/// Text for the notification when Steam refuses saved logins during an automatic renewal.
pub fn steam_refused_notice(names: &[&str]) -> NoticeText {
    let (title, refused) = match names {
        [name] => (
            format!("{name} needs a new sign-in"),
            "this saved login".into(),
        ),
        names => (
            format!("{} Steam accounts need a new sign-in", names.len()),
            format!("the saved logins of {}", listed(names)),
        ),
    };
    NoticeText {
        title,
        body: format!("Steam refused {refused}. Open {APP_NAME} to sign in again."),
        action: None,
        dismiss: "Close",
    }
}

/// The line after Cancel.
pub fn cancelled(task: &Task, active: Option<&str>) -> String {
    match (task, active) {
        (Task::Add, _) => "No account was added.".into(),
        (_, Some(active)) => format!("Cancelled. You are signed in as {active} again."),
        (_, None) => "Cancelled. Nobody is signed in, as before.".into(),
    }
}

/// Who gets a warning now, and who is next. `ending` has the shortest login first. With the warning
/// off, it says who would get one.
pub fn warnings(ending: &[(&str, u32)], warn_days: u32, is_on: bool) -> String {
    // Before that, Steam cannot renew a login, so a warning would not help.
    let warn_days = warn_days.min(RENEWABLE - 1);
    let due = ending.partition_point(|(_, days)| *days <= warn_days);
    let (now, later) = ending.split_at(due);
    let mut text = String::new();
    if !now.is_empty() {
        let names: Vec<_> = now.iter().map(|(name, _)| *name).collect();
        let get = match now.len() {
            _ if !is_on => "would get",
            1 => "gets",
            _ => "get",
        };
        text = format!("{} {get} a warning now.", listed(&names));
    }
    if let Some((name, days)) = later.first() {
        let wait = plural((days - warn_days) as usize, "day");
        text += &if now.is_empty() {
            let is = if is_on { "is" } else { "would be" };
            format!("{name} {is} next, in {wait}.")
        } else {
            format!(" {name} follows in {wait}.")
        };
    }
    text
}

/// "A and B", "A, B and 3 more"
fn listed(names: &[&str]) -> String {
    match names {
        [first, second, rest @ ..] if !rest.is_empty() => {
            format!("{first}, {second} and {} more", rest.len())
        }
        _ => names.join(" and "),
    }
}

/// The kinds of files in the dialogs of Windows.
pub const PICTURES: &str = "Pictures";
pub const PROGRAMS: &str = "Programs";

pub const NOT_SAVED: &str = "RASwitcher could not save this change.";

pub fn removed(name: &str) -> String {
    format!("{name} was removed.")
}

pub fn added_known(mail: &str) -> String {
    format!("{mail} was added. Windows already had its login.")
}

pub fn import_button(selected: usize) -> String {
    if selected == 0 {
        "Nothing selected".into()
    } else {
        format!("Import {}", plural(selected, "account"))
    }
}

pub const IMPORT: &str = "Import from TcNo";

/// The display during an import. `at` is counted from 1.
pub fn copying(launcher: &str, at: usize, of: usize) -> String {
    format!("Copying from TcNo: {launcher}, {at} of {of}")
}

pub fn imported(count: usize) -> String {
    format!("{} copied from TcNo.", plural(count, "account"))
}

/// Follows the line after an import if the user had to turn the encryption off for it.
pub const ENCRYPT_AGAIN: &str = "You can turn on TcNo's encryption again.";

/// The line on the page of the import if accounts are missing.
pub fn partly_imported(copied: usize, failed: usize) -> String {
    let failed = format!("{} could not be copied.", plural(failed, "account"));
    if copied == 0 {
        failed
    } else {
        format!("{} {failed}", imported(copied))
    }
}

pub fn tcno_unreadable(launchers: &[String]) -> String {
    let names: Vec<_> = launchers.iter().map(String::as_str).collect();
    let lists = if names.len() == 1 { "list" } else { "lists" };
    format!(
        "{APP_NAME} could not read TcNo's {lists} of {}.",
        listed(&names)
    )
}

pub const ALREADY_HERE: &str = "Already here";
pub const NEEDS_SIGN_IN: &str = "Needs a new sign-in";
pub const NO_LAUNCHER_HERE: &str = "Launcher not found";
pub const NOT_COPIED: &str = "Could not be copied";
pub const KNOWN_NOT_READ: &str =
    "RASwitcher could not read the Microsoft accounts that Windows knows.";
pub const TCNO_NOT_READ: &str = "RASwitcher could not read TcNo's account list.";
pub const NOT_ALL_COPIED: &str = "RASwitcher could not copy all accounts.";

pub fn tcno_problem(error: &raswitcher_core::error::Error) -> String {
    use raswitcher_core::error::Error;
    match error {
        Error::Problem(Problem::TcnoNotFound) => "TcNo was not found. Choose its folder.".into(),
        Error::Problem(Problem::TcnoEncrypted) => {
            "TcNo has encrypted its accounts. Turn this off in TcNo, then import again.".into()
        }
        _ => TCNO_NOT_READ.into(),
    }
}

/// The line below the label field.
pub fn own_name(launcher: &str, name: &str) -> String {
    format!("{launcher} calls this account {name}.")
}

pub fn first_label(launcher: &str) -> String {
    format!(
        "Signed in. Keep {} name and picture, or set your own.",
        whose(launcher)
    )
}

pub fn own_picture(launcher: &str) -> String {
    format!("Use {} picture", whose(launcher))
}

/// What the display asks or explains. The left button, or the only one, changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub sign: Sign,
    pub title: String,
    pub text: String,
    pub no: &'static str,
    pub yes: Option<String>,
}

/// The symbol in the dashed frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Game,
    Warning,
    Shield,
}

pub fn remove(name: &str, launcher: &Launcher) -> Question {
    let text = match launcher.kind {
        Kind::Steam => {
            "Steam forgets this login too. To use it again, you need its password.".into()
        }
        Kind::Xbox | Kind::Store => {
            format!("Windows keeps this account. Only {APP_NAME} forgets it.")
        }
        Kind::Recipe => format!(
            "Its saved login is deleted. To use it again, you sign in to {}.",
            launcher.name
        ),
    };
    Question {
        sign: Sign::Warning,
        title: format!("Remove {name}?"),
        text,
        no: "Keep it",
        yes: Some("Remove".into()),
    }
}

/// The design's table of problems.
pub fn problem(problem: &Problem, names: Names) -> Question {
    use Problem as P;
    let steam = names.launcher.name.as_str();
    let target = names.target.unwrap_or("This account");
    let ask = |sign, title: String, text: String, yes: &str| Question {
        sign,
        title,
        text,
        no: "Cancel",
        yes: Some(yes.into()),
    };
    let tell = |sign, title: String, text: String| Question {
        sign,
        title,
        text,
        no: "OK",
        yes: None,
    };
    let retry = |title: String, text: String| Question {
        no: "Leave it",
        ..ask(Sign::Warning, title, text, "Try again")
    };
    const ANYWAY: &str = "Switch anyway";
    const AS_ADMINISTRATOR: &str = "Restart as administrator";
    const RESTART: &str = "If Try again does not help, restart your PC.";
    match problem {
        P::GameRuns => ask(
            Sign::Game,
            "A game is running".into(),
            format!("The switch closes {steam}, and the game closes with it."),
            ANYWAY,
        ),
        P::ProgramOpen(program) => ask(
            Sign::Game,
            format!("{program} is still open"),
            format!("{steam} started it, and the switch closes both."),
            ANYWAY,
        ),
        P::FullScreen => ask(
            Sign::Game,
            "A full-screen program is running".into(),
            format!("If it is a game from {steam}, the switch closes it."),
            ANYWAY,
        ),
        P::GameNoticesKeys => ask(
            Sign::Game,
            "A game is running".into(),
            format!(
                "{APP_NAME} closes {steam} with Alt+F4, and the game could notice that key press."
            ),
            ANYWAY,
        ),
        P::XboxGameRuns => tell(
            Sign::Game,
            "An Xbox game is running".into(),
            "Close it first. The switch restarts a part of Windows that the game needs.".into(),
        ),
        P::DidNotClose(_) | P::XboxDidNotClose(_) => retry(
            match problem {
                P::XboxDidNotClose(_) => "The Xbox app did not close".into(),
                _ => format!("{steam} did not close"),
            },
            match names.active {
                Some(active) => {
                    format!("Nothing was changed. You are still signed in as {active}.")
                }
                None => "Nothing was changed.".into(),
            },
        ),
        P::RunsAsAdministrator => ask(
            Sign::Shield,
            format!("{steam} runs as administrator"),
            format!("{APP_NAME} needs the same rights to close it. Windows will ask you."),
            AS_ADMINISTRATOR,
        ),
        P::NeedsAdministrator => ask(
            Sign::Shield,
            format!("{steam} needs administrator rights"),
            format!("{APP_NAME} cannot switch it without them. Windows will ask you."),
            AS_ADMINISTRATOR,
        ),
        P::AdministratorRefused => tell(
            Sign::Shield,
            "Nothing was changed".into(),
            format!("{APP_NAME} did not get administrator rights."),
        ),
        P::NotAnAdministrator => tell(
            Sign::Shield,
            format!("{APP_NAME} can't close {steam} from this Windows account"),
            "Close it yourself, then switch again.".into(),
        ),
        P::LauncherNotFound => ask(
            Sign::Warning,
            format!("{steam} was not found"),
            "Choose its program file.".into(),
            "Choose program",
        ),
        P::LoginUnusable => ask(
            Sign::Warning,
            format!("{target} needs a new sign-in"),
            "Its saved login is missing or damaged.".into(),
            "Sign in",
        ),
        P::StatusNotSet => ask(
            Sign::Warning,
            format!("The status of {target} can't be set"),
            format!("{steam} has no readable settings for it on this PC. Friends would see its last status."),
            "Switch anyway",
        ),
        P::AccountUnknownToWindows => ask(
            Sign::Warning,
            "Windows no longer knows this account".into(),
            "Sign in to it once more.".into(),
            "Sign in",
        ),
        P::AccountListUnreadable => tell(
            Sign::Warning,
            format!("{} account list can't be read", whose(steam)),
            "Nothing was changed.".into(),
        ),
        P::DiskFull { drive, needed } => tell(
            Sign::Warning,
            format!("Not enough space on drive {drive}"),
            format!(
                "{APP_NAME} needs {} to save the login of {}.",
                size(*needed),
                names.active.unwrap_or(target)
            ),
        ),
        P::SwitchFailed => retry("The switch failed".into(), signed_in_again(names.active)),
        P::PreviousNotPutBack => tell(
            Sign::Warning,
            format!(
                "{} could not be put back",
                names.active.unwrap_or("The account")
            ),
            format!("Sign in in {} own window.", whose(steam)),
        ),
        P::DidNotStart => retry(
            format!("{steam} did not start"),
            format!("The switch is done, and {steam} will open as {target}."),
        ),
        // Gaming Services belongs to the Xbox app, also if the Store is switched.
        P::ServiceDidNotStart if matches!(names.launcher.kind, Kind::Xbox | Kind::Store) => retry(
            "Part of the Xbox app did not start".into(),
            format!("It runs in the background, and Xbox games need it. {RESTART}"),
        ),
        P::ServiceDidNotStart => retry(
            format!("Part of {steam} did not start"),
            format!("It runs in the background, and {steam} may need it. {RESTART}"),
        ),
        P::Interrupted => {
            let active = names.active.unwrap_or("the account");
            Question {
                no: "Leave it",
                ..ask(
                    Sign::Warning,
                    "The last switch was interrupted".into(),
                    format!("{APP_NAME} can close {steam} and sign {active} in again."),
                    &format!("Sign {active} in"),
                )
            }
        }
        P::AlreadySignedIn => tell(
            Sign::Warning,
            format!(
                "You are already signed in as {}",
                names.active.unwrap_or("this account")
            ),
            format!(
                "Nothing was changed. Always switch here, not in {steam}, so that {APP_NAME} can save the login first."
            ),
        ),
        P::OpenForOtherUser => tell(
            Sign::Warning,
            format!("{steam} is open in another Windows account"),
            "Both use the same files. Close it there first.".into(),
        ),
        P::BusyForOtherUser => tell(
            Sign::Warning,
            format!("{APP_NAME} is busy in another Windows account"),
            "Try again when it is done there.".into(),
        ),
        P::SignedInUnreadable => ask(
            Sign::Warning,
            format!("{APP_NAME} can't see who is signed in to {steam}"),
            "The switch signs this account out without saving its login.".into(),
            ANYWAY,
        ),
        P::TcnoNotFound => ask(
            Sign::Warning,
            "TcNo was not found".into(),
            "Choose its folder.".into(),
            "Choose folder",
        ),
        P::TcnoEncrypted => tell(
            Sign::Warning,
            "TcNo has encrypted its accounts".into(),
            "Turn this off in TcNo, then import again.".into(),
        ),
        P::UpdateNotDownloaded => retry(
            "The update could not be downloaded".into(),
            format!("You still have version {}.", env!("CARGO_PKG_VERSION")),
        ),
        P::UpdateNotInstalled => retry(
            "The update could not be installed".into(),
            format!("You still have version {}.", env!("CARGO_PKG_VERSION")),
        ),
        P::UpdateNotGenuine => tell(
            Sign::Shield,
            "This update is not genuine".into(),
            format!("{APP_NAME} did not install it."),
        ),
        P::PictureUnusable => tell(
            Sign::Warning,
            "This picture can't be used".into(),
            "It is damaged or larger than 20 MB.".into(),
        ),
        P::AccountListLost => tell(
            Sign::Warning,
            "Your account list is damaged".into(),
            "There is no good backup, so please add your accounts again. Your launchers stay signed in."
                .into(),
        ),
        P::DataFromNewerVersion => Question {
            no: "Quit",
            ..tell(
                Sign::Warning,
                format!("A newer {APP_NAME} has saved your data"),
                "Install that version again.".into(),
            )
        },
    }
}

fn signed_in_again(active: Option<&str>) -> String {
    match active {
        Some(active) => format!("You are signed in as {active} again."),
        None => "Nobody is signed in, as before.".into(),
    }
}

/// "2 GB", rounded up.
fn size(bytes: u64) -> String {
    const MB: u64 = 1 << 20;
    if bytes > 999 * MB {
        format!("{} GB", bytes.div_ceil(1024 * MB))
    } else {
        format!("{} MB", bytes.div_ceil(MB))
    }
}

pub fn update_to(version: Version) -> String {
    format!("Update to {version}")
}

/// Stands in place of a name while the update is installed.
pub fn version(version: Version) -> String {
    format!("Version {version}")
}

/// The line on the display during an update.
pub fn update_step(step: update::Step) -> String {
    match step {
        update::Step::Downloading(version) => format!("Downloading version {version}"),
        update::Step::Checking => "Checking that the file is genuine".into(),
        update::Step::Installing => format!("Installing. {APP_NAME} opens again by itself"),
    }
}

/// The note at the first start after an update.
pub fn updated(version: Version) -> String {
    format!("{APP_NAME} is now version {version}.")
}

pub fn signed_in_to(launcher: &str) -> String {
    format!("Signed in to {launcher}")
}

pub const NO_ACCOUNT: &str = "No account yet";

pub fn no_account(launcher: &str) -> String {
    format!("Press Add account and sign in to {launcher}. RASwitcher then saves the login.")
}

pub const NO_LAUNCHER: &str = "No launcher yet";
pub const NO_LAUNCHER_YET: &str = "This early version cannot switch real accounts.";

/// The line in place of an empty list.
pub fn empty_list(launcher: &str, query: &str, has_accounts: bool) -> String {
    if has_accounts {
        format!("No account matches “{query}”.")
    } else {
        format!("Your {launcher} accounts will be listed here.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::{
        FontRef, MetadataProvider,
        instance::{LocationRef, Size},
    };
    use time::macros::date;

    fn epic() -> Launcher {
        Launcher {
            id: "epic".into(),
            name: "Epic Games".into(),
            kind: Kind::Recipe,
            icon: b"",
            accounts: vec![],
            signed_in: None,
            switches: 0,
            switch_seconds: 0.0,
        }
    }

    #[test]
    fn a_step_names_the_launcher_and_the_account() {
        let epic = epic();
        let steam = Launcher {
            name: "Steam".into(),
            kind: Kind::Steam,
            ..epic.clone()
        };
        let names = |launcher| Names {
            launcher,
            active: Some("Coyote"),
            target: Some("Bulldog"),
        };
        let switch = Task::Switch("e2".into(), None);
        let line = |at, task: &Task| step(at, task, names(&epic));
        assert_eq!(line(Step::Closing, &switch), "Closing Epic Games");
        assert_eq!(line(Step::Saving, &switch), "Saving Coyote's login");
        assert_eq!(line(Step::Writing, &switch), "Setting Bulldog");
        assert_eq!(line(Step::Confirming, &switch), "Checking the account");
        assert_eq!(
            line(Step::Starting, &Task::Add),
            "Opening Epic Games' sign-in window"
        );
        assert_eq!(line(Step::Saving, &Task::Add), "Saving the login");
        assert_eq!(
            step(Step::Starting, &Task::Renew(vec![]), names(&steam)),
            "Renewing: opening Steam"
        );
    }

    #[test]
    fn a_new_xbox_account_is_shown_step_by_step() {
        let xbox = Launcher {
            name: "Xbox".into(),
            kind: Kind::Xbox,
            ..epic()
        };
        let names = Names {
            launcher: &xbox,
            active: Some("Grizzly"),
            target: None,
        };
        for (at, text) in [
            (Step::Closing, "Closing Xbox"),
            (Step::Writing, "Signing out in the Xbox app"),
            (Step::Starting, "Opening the Xbox app"),
            (
                Step::WaitingForSignIn,
                "Sign in with the new account in the Xbox app",
            ),
            (Step::FinishingSignIn, "The Xbox app is loading the account"),
        ] {
            assert_eq!(step(at, &Task::Add, names), text);
        }
    }

    #[test]
    fn the_settings_name_who_gets_a_warning() {
        let ending = [
            ("LAN spare", 12),
            ("Garage sale", 40),
            ("Pug", 59),
            ("tiger.exe", 60),
        ];
        for (days, text) in [
            (5, "LAN spare is next, in 7 days."),
            (
                20,
                "LAN spare gets a warning now. Garage sale follows in 20 days.",
            ),
            (
                40,
                "LAN spare and Garage sale get a warning now. Pug follows in 19 days.",
            ),
            (
                60,
                "LAN spare, Garage sale and 1 more get a warning now. tiger.exe follows in 1 day.",
            ),
        ] {
            assert_eq!(warnings(&ending, days, true), text);
        }
        assert_eq!(warnings(&[], 20, true), "");
        assert_eq!(
            warnings(&ending, 5, false),
            "LAN spare would be next, in 7 days."
        );
        assert_eq!(
            warnings(&ending, 20, false),
            "LAN spare would get a warning now. Garage sale follows in 20 days."
        );
    }

    #[test]
    fn a_screen_reader_gets_whole_sentences() {
        let texts = spoken(["Remove Pug?", "It is gone then.", " "]);
        assert_eq!(texts, "Remove Pug? It is gone then.");
        let texts = spoken(["Grizzly", "Signed in to Steam", "198 days left"]);
        assert_eq!(texts, "Grizzly. Signed in to Steam. 198 days left.");
    }

    /// The list is 184 pixels wide. Its margins, the icon and the gaps take 75 of them, and the number
    /// of accounts takes the rest.
    #[test]
    fn every_launcher_fits_in_the_list_next_to_two_digits() {
        let font = include_bytes!("../assets/fonts/Archivo-450.ttf");
        let font = FontRef::new(font).unwrap();
        let width = |text: &str, size: f32| {
            let widths = font.glyph_metrics(Size::new(size), LocationRef::default());
            let letters = text
                .chars()
                .map(|letter| font.charmap().map(letter).unwrap());
            letters
                .map(|l| widths.advance_width(l).unwrap())
                .sum::<f32>()
        };
        for name in
            raswitcher_core::launcher::KEYS.map(raswitcher_core::recipe::catalog::shown_name)
        {
            let needed = width(short_name(name), 13.0) + width("88", 12.0);
            assert!(needed <= 184.0 - 75.0, "{name}: {needed}");
        }
    }

    #[test]
    fn a_renewal_names_what_it_did_and_what_not() {
        let until = date!(2027 - 07 - 21);
        assert_eq!(
            renewed("Steam", 2, &[], until, &[], &[], None),
            "2 logins renewed. They last until 21 July 2027."
        );
        assert_eq!(
            renewed("Steam", 1, &[], until, &["LAN spare"], &[], None),
            "1 login renewed. It lasts until 21 July 2027. Steam did not renew LAN spare."
        );
        assert_eq!(
            renewed(
                "Steam",
                0,
                &[],
                until,
                &["LAN spare", "Garage sale"],
                &[],
                None
            ),
            "Steam did not renew LAN spare, Garage sale."
        );
        assert_eq!(
            renewed("Steam", 0, &["Pug"], until, &[], &[], None),
            "Pug did not need a renewal. It lasts until 21 July 2027."
        );
        assert_eq!(
            renewed("Steam", 1, &["Pug"], until, &[], &[], None),
            "1 login renewed. Pug did not need a renewal. They last until 21 July 2027."
        );
        let refused = |names| renewed("Steam", 0, &[], until, &[], names, None);
        assert_eq!(refused(&["LAN spare"]), "LAN spare needs a new sign-in.");
        assert_eq!(
            refused(&["LAN spare", "Garage sale"]),
            "LAN spare, Garage sale need a new sign-in."
        );
        assert_eq!(
            renewed("Steam", 0, &[], until, &[], &[], Some(Early::NotConfirmed)),
            "Steam did not sign in in time. Try again later."
        );
        assert_eq!(
            renewed(
                "Steam",
                1,
                &[],
                until,
                &[],
                &["Pug"],
                Some(Early::Cancelled)
            ),
            "1 login renewed. It lasts until 21 July 2027. Pug needs a new sign-in. The renewal was \
             cancelled."
        );
    }

    /// Every row of the design's table, with the names that the table uses.
    #[cfg(feature = "demo")]
    #[test]
    fn the_problems_are_told_as_in_the_design() {
        let design = include_str!("../../../docs/designs/raswitcher.md");
        let table = design
            .split("| Problem | Title and sentence, with Steam as the example | Buttons |")
            .nth(1)
            .unwrap();
        let rows: Vec<_> = table
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .map(|line| {
                let cells: Vec<_> = line.trim_matches('|').split(" | ").map(str::trim).collect();
                let (title, text) = cells[1].trim_start_matches("**").split_once("**").unwrap();
                (
                    title.to_owned(),
                    text.trim().to_owned(),
                    cells[2].to_owned(),
                )
            })
            .collect();
        let problems = crate::demo::problems();
        assert_eq!(rows.len(), problems.len());
        for (row, kind) in rows.into_iter().zip(problems) {
            let launcher = Launcher {
                name: match kind {
                    Problem::ProgramOpen(_) => "Epic Games",
                    Problem::GameNoticesKeys => "Discord",
                    Problem::NeedsAdministrator | Problem::SignedInUnreadable => "EA app",
                    Problem::ServiceDidNotStart => "Ubisoft Connect",
                    _ => "Steam",
                }
                .into(),
                ..epic()
            };
            let names = Names {
                launcher: &launcher,
                active: Some(match kind {
                    Problem::DiskFull { .. } => "Coyote",
                    _ => "Grizzly",
                }),
                target: Some(match kind {
                    Problem::LoginUnusable => "Coyote",
                    _ => "Jellyfish",
                }),
            };
            let Question {
                title,
                text,
                no,
                yes,
                ..
            } = problem(&kind, names);
            let text = text.replace(env!("CARGO_PKG_VERSION"), "1.2.2");
            let buttons = yes.map_or(no.into(), |yes| format!("{no}, {yes}"));
            assert_eq!((format!("{title}."), text, buttons), row);
        }
    }

    #[test]
    fn an_update_is_told_as_in_the_mockup() {
        let mockup = include_str!("../../../docs/designs/mockup.html");
        let version = Version::parse("1.2.3").unwrap();
        let steps = [
            update::Step::Downloading(version),
            update::Step::Checking,
            update::Step::Installing,
        ];
        let steps = steps.map(|step| update_step(step).replace("1.2.3", "${version}"));
        let [downloading, checking, installing] = steps;
        let steps = format!("[`{downloading}`, '{checking}', '{installing}']");
        assert!(mockup.contains(&steps), "{steps}");
        let note = updated(version).replace("1.2.3.", "${version}.");
        assert!(mockup.contains(&format!("app.note = `{note}`")), "{note}");
    }

    #[test]
    fn a_service_that_did_not_start_is_named_after_its_program() {
        for (kind, title) in [
            (Kind::Recipe, "Part of Epic Games did not start"),
            (Kind::Xbox, "Part of the Xbox app did not start"),
            (Kind::Store, "Part of the Xbox app did not start"),
        ] {
            let launcher = Launcher { kind, ..epic() };
            let names = Names {
                launcher: &launcher,
                active: None,
                target: None,
            };
            let question = problem(&Problem::ServiceDidNotStart, names);
            assert_eq!(question.title, title);
            assert_eq!(question.yes.as_deref(), Some("Try again"));
        }
    }

    #[test]
    fn a_store_job_names_the_xbox_app_that_did_not_close() {
        let store = Launcher {
            kind: Kind::Store,
            name: "Microsoft Store".into(),
            ..epic()
        };
        let names = Names {
            launcher: &store,
            active: None,
            target: None,
        };
        let title = |kind: Problem| problem(&kind, names).title;
        assert_eq!(
            title(Problem::DidNotClose(vec![])),
            "Microsoft Store did not close"
        );
        assert_eq!(
            title(Problem::XboxDidNotClose(vec![])),
            "The Xbox app did not close"
        );
    }

    #[test]
    fn a_problem_leaves_out_the_name_if_nobody_was_signed_in() {
        let epic = epic();
        let text = |active, kind: &Problem| {
            let names = Names {
                launcher: &epic,
                active,
                target: Some("Bulldog"),
            };
            problem(kind, names).text
        };
        let closed = Problem::DidNotClose(vec![]);
        assert_eq!(
            text(Some("Coyote"), &closed),
            "Nothing was changed. You are still signed in as Coyote."
        );
        assert_eq!(text(None, &closed), "Nothing was changed.");
        assert_eq!(
            text(None, &Problem::SwitchFailed),
            "Nobody is signed in, as before."
        );
    }

    #[test]
    fn a_size_is_rounded_up() {
        assert_eq!(size(2 << 30), "2 GB");
        assert_eq!(size((2 << 30) + 1), "3 GB");
        assert_eq!(size(5 << 20), "5 MB");
        assert_eq!(size(1), "1 MB");
    }

    #[test]
    fn stats_summary_uses_singular_date_and_today() {
        use raswitcher_core::os::Clock;
        let clock = crate::clock::PcClock::new(0);
        let today = clock.now().date();
        assert_eq!(
            stats_summary(1, Some(date!(2026 - 10 - 03)), &clock),
            "1 switch since 3 October. Counted on this PC and sent nowhere."
        );
        assert_eq!(
            stats_summary(0, Some(today), &clock),
            "0 switches since today. Counted on this PC and sent nowhere."
        );
        assert_eq!(
            stats_summary(2, None, &clock),
            "2 switches since today. Counted on this PC and sent nowhere."
        );
        // Turn of the year and a clock set back both include the year.
        struct FixedClock(time::OffsetDateTime);
        impl raswitcher_core::os::Clock for FixedClock {
            fn now(&self) -> time::OffsetDateTime {
                self.0
            }
            fn utc_to_local(&self, at: time::OffsetDateTime) -> time::PlainDateTime {
                time::PlainDateTime::new(at.date(), at.time())
            }
            fn local_to_utc(&self, at: time::PlainDateTime) -> time::OffsetDateTime {
                at.assume_utc()
            }
            fn sleep(&self, _: std::time::Duration) {}
        }
        let new_year = FixedClock(time::macros::datetime!(2026-01-01 00:05 UTC));
        assert_eq!(
            stats_summary(154, Some(date!(2025 - 12 - 31)), &new_year),
            "154 switches since 31 December 2025. Counted on this PC and sent nowhere."
        );
        let earlier = FixedClock(time::macros::datetime!(2026-12-22 06:00 UTC));
        assert_eq!(
            stats_summary(5, Some(date!(2027 - 01 - 05)), &earlier),
            "5 switches since 5 January 2027. Counted on this PC and sent nowhere."
        );
    }

    #[test]
    fn one_is_not_plural() {
        assert_eq!(renew(1), "Renew 1 login");
        assert_eq!(renew(2), "Renew 2 logins");
        assert_eq!(days(Life::Days(1)), "1 day");
    }

    #[test]
    fn notice_handles_empty_single_multiple_unknown_last_day_and_refused() {
        assert_eq!(due_logins_notice(&[]), None);

        let until = date!(2027 - 07 - 21);
        assert_eq!(
            due_logins_notice(&[DueLogin {
                name: "LAN spare",
                when: LoginDue::Days { days: 12, until },
            }]),
            Some(NoticeText {
                title: "LAN spare: 12 days left".into(),
                body: "Renew this Steam login before 21 July, or you will have to sign in again."
                    .into(),
                action: Some("Renew now".into()),
                dismiss: "Later",
            })
        );
        assert_eq!(
            due_logins_notice(&[DueLogin {
                name: "LAN spare",
                when: LoginDue::Days { days: 1, until },
            }])
            .unwrap()
            .title,
            "LAN spare: 1 day left"
        );
        assert_eq!(
            due_logins_notice(&[DueLogin {
                name: "LAN spare",
                when: LoginDue::Days { days: 0, until },
            }]),
            Some(NoticeText {
                title: "LAN spare: last day".into(),
                body: "Renew this Steam login today, or you will have to sign in again.".into(),
                action: Some("Renew now".into()),
                dismiss: "Later",
            })
        );
        assert_eq!(
            due_logins_notice(&[DueLogin {
                name: "player@example.com",
                when: LoginDue::Unknown,
            }]),
            Some(NoticeText {
                title: "player@example.com: end date unknown".into(),
                body: "Renew this Steam login to check how long it lasts.".into(),
                action: Some("Renew now".into()),
                dismiss: "Later",
            })
        );

        let two = [
            DueLogin {
                name: "LAN spare",
                when: LoginDue::Days { days: 12, until },
            },
            DueLogin {
                name: "Garage sale",
                when: LoginDue::Days { days: 1, until },
            },
        ];
        assert_eq!(
            due_logins_notice(&two),
            Some(NoticeText {
                title: "2 Steam logins end soon".into(),
                body: "LAN spare in 12 days and Garage sale in 1 day.".into(),
                action: Some("Renew both".into()),
                dismiss: "Later",
            })
        );

        let three_with_unknown = [
            DueLogin {
                name: "LAN spare",
                when: LoginDue::Days { days: 0, until },
            },
            DueLogin {
                name: "very.long.address@example.com",
                when: LoginDue::Unknown,
            },
            DueLogin {
                name: "Garage sale",
                when: LoginDue::Days { days: 5, until },
            },
        ];
        assert_eq!(
            due_logins_notice(&three_with_unknown),
            Some(NoticeText {
                title: "3 Steam logins may end soon".into(),
                body: "LAN spare today, very.long.address@example.com (unknown) and 1 more.".into(),
                action: Some("Renew all 3".into()),
                dismiss: "Later",
            })
        );

        assert_eq!(
            steam_refused_notice(&["Coyote"]),
            NoticeText {
                title: "Coyote needs a new sign-in".into(),
                body: "Steam refused this saved login. Open RASwitcher to sign in again.".into(),
                action: None,
                dismiss: "Close",
            }
        );
        let several = steam_refused_notice(&["Coyote", "Pug"]);
        assert_eq!(several.title, "2 Steam accounts need a new sign-in");
        assert_eq!(
            several.body,
            "Steam refused the saved logins of Coyote and Pug. Open RASwitcher to sign in again."
        );
    }
}
