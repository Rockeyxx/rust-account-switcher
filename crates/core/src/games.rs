//! Whether a game runs, and whether the user is away.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use crate::error::{Problem, Result};
use crate::launcher::Answers;
use crate::os::{Hive, Key, Owner, Packages, Program, Programs, Registry, Screen, Session, Value};

/// Games that a recipe names among the programs of its launcher.
const GAMES: [&str; 8] = [
    "EscapeFromTarkov.exe",
    "League of Legends.exe",
    "LoR.exe",
    "VALORANT.exe",
    "VALORANT-Win64-Shipping.exe",
    "MTGA.exe",
    "Albion-Online.exe",
    "RobloxPlayerBeta.exe",
];

/// Steam counts this program as a running game all day.
const WALLPAPER_ENGINE: u32 = 431960;

/// Folders that hold only games from the Xbox app and the Store.
const GAME_FOLDERS: [&str; 2] = ["XboxGames", "ModifiableWindowsApps"];
/// Every package of a game has this file.
const GAME_FILE: &str = "MicrosoftGame.config";
/// The Xbox app and its helpers have that file as well. Whether the Store has it is not known, but an
/// open Store is never a game.
const NO_GAMES: [&str; 3] = [
    "microsoft.gaming",
    "microsoft.xbox",
    "microsoft.windowsstore",
];

const AWAY_AFTER: Duration = Duration::from_secs(5 * 60);

/// A launcher that a job wants to close, or another one on this PC.
#[derive(Debug, Clone, Copy)]
pub struct Closes<'a> {
    pub kind: Kind,
    /// File names of its programs, such as `steam.exe`.
    pub names: &'a [String],
    pub folder: &'a Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Steam,
    Other,
    /// Discord and Spotify. They are closed with keys that any game could notice.
    WithKeys,
}

/// Asks the user before a launcher is closed while a game seems to run. A launcher calls this in
/// `check`. `others` are the other launchers on this PC. They count only for Discord and Spotify,
/// because a game of any launcher could notice the keys.
pub fn ask_before_closing(
    system: &(impl Programs + Registry + Session + Packages + ?Sized),
    launcher: Closes<'_>,
    others: &[Closes<'_>],
    answers: &Answers,
) -> Result<()> {
    let programs = own_programs(system)?;
    let mut started = started_by(system, launcher, &programs)?;
    let of_steam = running_in_steam(system)?;
    let named_game = |p: &Program| {
        let of_the_launcher = launcher.names.iter().any(|n| same(n, &p.name));
        is_game(p) && (of_the_launcher || launcher.kind == Kind::WithKeys)
    };
    let game = programs.iter().any(named_game)
        || (launcher.kind != Kind::Other && of_steam.is_some_and(|id| id != WALLPAPER_ENGINE));
    // It ends together with Steam, also if it shows no window.
    if launcher.kind == Kind::Steam && of_steam == Some(WALLPAPER_ENGINE) && started.is_empty() {
        started.push("Wallpaper Engine".into());
    }
    let full = system.screen() == Screen::Full;

    if launcher.kind == Kind::WithKeys {
        // Closing takes these programs with it, so the question names each of them.
        ask_about(&started, answers)?;
        let noticed = game
            || full
            || !started.is_empty()
            || has_xbox_game(system, &programs)
            || any_has_started(system, others, &programs)?;
        if noticed {
            answers.ask(Problem::GameNoticesKeys)?;
        }
        return Ok(());
    }
    // One question is enough: the window and the full screen most likely belong to this game.
    if game {
        return answers.ask(Problem::GameRuns);
    }
    if !started.is_empty() {
        return ask_about(&started, answers);
    }
    if full {
        answers.ask(Problem::FullScreen)?;
    }
    Ok(())
}

fn ask_about(titles: &[String], answers: &Answers) -> Result<()> {
    titles
        .iter()
        .try_for_each(|title| answers.ask(Problem::ProgramOpen(title.clone())))
}

/// Whether nobody uses the PC: no game runs, and the screen is locked or there was no input for 5
/// minutes. Wallpaper Engine counts here, because a renewal would end it together with Steam.
pub fn user_is_away(
    system: &(impl Programs + Registry + Session + Packages + ?Sized),
    launchers: &[Closes<'_>],
) -> Result<bool> {
    if user_is_here(system)
        || system.screen() == Screen::Full
        || running_in_steam(system)?.is_some()
    {
        return Ok(false);
    }
    let programs = own_programs(system)?;
    if programs.iter().any(is_game) || has_xbox_game(system, &programs) {
        return Ok(false);
    }
    Ok(!any_has_started(system, launchers, &programs)?)
}

/// Whether somebody has used the keyboard or the mouse in the last 5 minutes. With a locked screen,
/// nobody has.
pub fn user_is_here(system: &(impl Session + ?Sized)) -> bool {
    system.screen() != Screen::Locked && system.idle_for() < AWAY_AFTER
}

/// Stops an Xbox or Store job while a game from the Xbox app runs, because the job restarts a service
/// that the game needs.
pub fn refuse_while_xbox_game_runs(system: &(impl Programs + Packages + ?Sized)) -> Result<()> {
    if xbox_game_runs(system)? {
        return Err(Problem::XboxGameRuns.into());
    }
    Ok(())
}

/// Whether a game from the Xbox app runs for any Windows user. They all share its service.
pub fn xbox_game_runs(system: &(impl Programs + Packages + ?Sized)) -> Result<bool> {
    Ok(has_xbox_game(system, &system.programs()?))
}

fn has_xbox_game(system: &(impl Programs + Packages + ?Sized), programs: &[Program]) -> bool {
    programs.iter().any(|p| is_xbox_game(system, p.id))
}

fn is_xbox_game(system: &(impl Programs + Packages + ?Sized), program: u32) -> bool {
    let package = system.package_of(program);
    if let Some(package) = &package {
        let name = package.to_lowercase();
        if NO_GAMES.iter().any(|start| name.starts_with(start)) {
            return false;
        }
    }
    let folder = package.and_then(|package| system.package_folder(&package));
    if folder.is_some_and(|folder| folder.join(GAME_FILE).is_file()) {
        return true;
    }
    let file = system.program_file(program).unwrap_or_default();
    let mut parts = file.parent().into_iter().flat_map(Path::components);
    parts.any(|part| {
        let part = part.as_os_str().to_string_lossy();
        GAME_FOLDERS.iter().any(|folder| same(folder, &part))
    })
}

/// Whether a program with a window runs that one of these launchers has started.
fn any_has_started(
    system: &(impl Programs + ?Sized),
    launchers: &[Closes<'_>],
    programs: &[Program],
) -> Result<bool> {
    for launcher in launchers {
        if !started_by(system, *launcher, programs)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Steam sets this value to the number of the game while one runs.
fn running_in_steam(system: &(impl Registry + ?Sized)) -> Result<Option<u32>> {
    let key = Key::new(Hive::CurrentUser, r"Software\Valve\Steam");
    let game = system.value(&key, "RunningAppID")?;
    Ok(match game {
        Some(Value::Dword(id)) if id != 0 => Some(id),
        _ => None,
    })
}

fn own_programs(system: &(impl Programs + ?Sized)) -> Result<Vec<Program>> {
    let mut programs = system.programs()?;
    programs.retain(|p| p.owner == Owner::User);
    Ok(programs)
}

fn is_game(program: &Program) -> bool {
    GAMES.iter().any(|name| same(name, &program.name))
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The windows of programs that the launcher has started and that its recipe does not name.
fn started_by(
    system: &(impl Programs + ?Sized),
    launcher: Closes<'_>,
    programs: &[Program],
) -> Result<Vec<String>> {
    let own: Vec<u32> = crate::os::running(system, launcher.names, launcher.folder)?
        .iter()
        .map(|p| p.id)
        .collect();
    let parents: BTreeMap<u32, u32> = programs.iter().map(|p| (p.id, p.parent)).collect();
    let from_launcher = |program: &Program| {
        // Windows can use the ID of an ended program again, so parents can form a ring.
        std::iter::successors(Some(program.parent), |id| parents.get(id).copied())
            .take(programs.len() + 1)
            .any(|id| own.contains(&id))
    };
    let mut titles = Vec::new();
    for program in programs {
        if own.contains(&program.id) || !from_launcher(program) {
            continue;
        }
        if let Some(title) = system.window_title(program.id) {
            titles.push(match title.trim() {
                "" => program.name.trim_end_matches(".exe").to_owned(),
                title => title.to_owned(),
            });
        }
    }
    Ok(titles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::os::fake::{Fake, Running};

    struct Pc {
        fake: Fake,
        names: Vec<String>,
        kind: Kind,
    }

    impl Pc {
        fn new(kind: Kind, names: &[&str]) -> Self {
            Self {
                fake: Fake::new("/pc"),
                names: names.iter().map(|n| (*n).into()).collect(),
                kind,
            }
        }

        fn closes(&self) -> Closes<'_> {
            Closes {
                kind: self.kind,
                names: &self.names,
                folder: Path::new("/launcher"),
            }
        }

        fn steam_game(self, id: u32) -> Self {
            let key = Key::new(Hive::CurrentUser, r"Software\Valve\Steam");
            self.fake
                .set_value(&key, "RunningAppID", &Value::Dword(id))
                .unwrap();
            self
        }

        fn run(&self, name: &str, parent: u32, window: Option<&str>) -> u32 {
            self.fake.run(Running {
                parent,
                window: window.map(Into::into),
                ..Running::new(format!("/launcher/{name}"))
            })
        }

        /// The questions that come up one after the other.
        fn questions(&self) -> Vec<Problem> {
            self.questions_with(&[])
        }

        fn questions_with(&self, others: &[Closes<'_>]) -> Vec<Problem> {
            let mut answers = Answers::default();
            let mut asked = Vec::new();
            loop {
                match ask_before_closing(&self.fake, self.closes(), others, &answers) {
                    Ok(()) => return asked,
                    Err(Error::Problem(problem)) => {
                        assert!(!asked.contains(&problem), "asked twice");
                        answers.agree(problem.clone());
                        asked.push(problem);
                    }
                    Err(error) => panic!("{error}"),
                }
            }
        }

        fn away(&self) -> bool {
            user_is_away(&self.fake, &[self.closes()]).unwrap()
        }
    }

    fn open(title: &str) -> Problem {
        Problem::ProgramOpen(title.into())
    }

    #[test]
    fn a_steam_game_counts_for_steam_only() {
        let steam = Pc::new(Kind::Steam, &["steam.exe"]);
        assert_eq!(steam.questions(), []);
        assert_eq!(steam.steam_game(0).questions(), []);
        let steam = Pc::new(Kind::Steam, &["steam.exe"]).steam_game(440);
        assert_eq!(steam.questions(), [Problem::GameRuns]);
        let epic = Pc::new(Kind::Other, &["EpicGamesLauncher.exe"]).steam_game(440);
        assert_eq!(epic.questions(), []);
    }

    #[test]
    fn wallpaper_engine_is_no_game_but_ends_with_steam() {
        let discord = Pc::new(Kind::WithKeys, &["Discord.exe"]).steam_game(WALLPAPER_ENGINE);
        assert_eq!(discord.questions(), []);

        let steam = Pc::new(Kind::Steam, &["steam.exe"]).steam_game(WALLPAPER_ENGINE);
        assert_eq!(steam.questions(), [open("Wallpaper Engine")]);
        let id = steam.run("steam.exe", 0, Some("Steam"));
        steam.run("wallpaper64.exe", id, Some("Wallpaper UI"));
        assert_eq!(steam.questions(), [open("Wallpaper UI")]);

        steam.fake.set_screen(Screen::Locked, Duration::ZERO);
        assert!(!steam.away());
    }

    #[test]
    fn a_named_game_counts_for_the_launcher_that_names_it() {
        let riot = Pc::new(Kind::Other, &["RiotClientServices.exe", "VALORANT.exe"]);
        riot.run("RiotClientServices.exe", 0, Some("Riot Client"));
        assert_eq!(riot.questions(), []);
        riot.run("valorant.exe", 0, None);
        assert_eq!(riot.questions(), [Problem::GameRuns]);

        let epic = Pc::new(Kind::Other, &["EpicGamesLauncher.exe"]);
        epic.run("VALORANT.exe", 0, None);
        assert_eq!(epic.questions(), []);
    }

    #[test]
    fn a_program_that_the_launcher_has_started_counts_if_it_has_a_window() {
        let epic = Pc::new(Kind::Other, &["EpicGamesLauncher.exe", "EpicWebHelper.exe"]);
        let launcher = epic.run("EpicGamesLauncher.exe", 0, Some("Epic Games"));
        epic.run("EpicWebHelper.exe", launcher, Some("Epic Games"));
        epic.run("helper.exe", launcher, None);
        epic.run("notepad.exe", 0, Some("Notes"));
        assert_eq!(epic.questions(), []);

        let start = epic.run("start.exe", launcher, None);
        epic.run("Fortnite.exe", start, Some("Fortnite  "));
        epic.run("editor.exe", launcher, Some(""));
        assert_eq!(epic.questions(), [open("Fortnite"), open("editor")]);
    }

    #[test]
    fn a_ring_of_parents_ends() {
        let epic = Pc::new(Kind::Other, &["EpicGamesLauncher.exe"]);
        let first = epic.run("a.exe", 1008, Some("A"));
        assert_eq!((first, epic.run("b.exe", first, Some("B"))), (1004, 1008));
        assert_eq!(epic.questions(), []);
    }

    #[test]
    fn a_full_screen_counts_for_every_launcher() {
        let epic = Pc::new(Kind::Other, &["EpicGamesLauncher.exe"]);
        epic.fake.set_screen(Screen::Full, Duration::ZERO);
        assert_eq!(epic.questions(), [Problem::FullScreen]);
        epic.fake.set_screen(Screen::Locked, Duration::ZERO);
        assert_eq!(epic.questions(), []);
    }

    #[test]
    fn every_sign_counts_for_discord() {
        let discord = || Pc::new(Kind::WithKeys, &["Discord.exe"]);
        assert_eq!(discord().questions(), []);
        assert_eq!(
            discord().steam_game(440).questions(),
            [Problem::GameNoticesKeys]
        );

        let game = discord();
        game.run("VALORANT.exe", 0, None);
        assert_eq!(game.questions(), [Problem::GameNoticesKeys]);

        let full = discord();
        full.fake.set_screen(Screen::Full, Duration::ZERO);
        assert_eq!(full.questions(), [Problem::GameNoticesKeys]);

        let started = discord();
        let id = started.run("Discord.exe", 0, Some("Discord"));
        started.run("activity.exe", id, Some("Activity"));
        assert_eq!(
            started.questions(),
            [open("Activity"), Problem::GameNoticesKeys]
        );
    }

    #[test]
    fn a_game_of_another_launcher_counts_for_discord_only() {
        let epic = ["EpicGamesLauncher.exe".to_owned()];
        let epic = Closes {
            kind: Kind::Other,
            names: &epic,
            folder: Path::new("/launcher"),
        };
        let discord = (
            Kind::WithKeys,
            "Discord.exe",
            vec![Problem::GameNoticesKeys],
        );
        for (kind, name, asked) in [discord, (Kind::Other, "Launcher.exe", vec![])] {
            let pc = Pc::new(kind, &[name]);
            pc.run(name, 0, Some("Open"));
            let id = pc.run("EpicGamesLauncher.exe", 0, Some("Epic Games"));
            assert_eq!(pc.questions_with(&[epic]), []);
            // It does not close together with Discord, so no question names it.
            pc.run("Game.exe", id, Some("A game in a window"));
            assert_eq!(pc.questions_with(&[epic]), asked);
        }
    }

    /// The file of a program, the package it belongs to, and whether it is a game.
    const XBOX_GAMES: [(&str, Option<&str>, bool); 9] = [
        (
            "store/WinStore.App.exe",
            Some("Microsoft.WindowsStore_8wekyb3d8bbwe"),
            false,
        ),
        ("games/Example Game/game.exe", Some("Example.Game_1"), true),
        ("apps/notes.exe", Some("Example.Notes_1"), false),
        ("XboxGames/Example/Content/game.exe", None, true),
        (
            "xboxgames/Example/Content/game.exe",
            Some("Missing_1"),
            true,
        ),
        ("ModifiableWindowsApps/Example/game.exe", None, true),
        ("apps/XboxGames.exe", None, false),
        (
            "xbox/app.exe",
            Some("Microsoft.GamingApp_8wekyb3d8bbwe"),
            false,
        ),
        (
            "bar/app.exe",
            Some("Microsoft.XboxGamingOverlay_8wekyb3d8bbwe"),
            false,
        ),
    ];

    #[test]
    fn a_game_from_the_xbox_app_is_known_by_its_package_or_its_folder() {
        for (file, package, game) in XBOX_GAMES {
            for owner in [Owner::User, Owner::OtherUser] {
                let case = format!("{file}, {package:?}, {owner:?}");
                let folder = tempfile::tempdir().unwrap();
                let discord = Pc {
                    fake: Fake::new(folder.path()),
                    ..Pc::new(Kind::WithKeys, &["Discord.exe"])
                };
                let file = folder.path().join(file);
                let of_package = file.parent().unwrap();
                std::fs::create_dir_all(of_package).unwrap();
                if let Some(package) = package.filter(|package| *package != "Missing_1") {
                    discord.fake.install_package(package, of_package);
                    // The Xbox app has this file too.
                    if !package.contains("Notes") {
                        std::fs::write(of_package.join("MicrosoftGame.config"), "").unwrap();
                    }
                }
                discord.fake.run(Running {
                    owner,
                    package: package.map(Into::into),
                    ..Running::new(&file)
                });
                assert_eq!(xbox_game_runs(&discord.fake).unwrap(), game, "{case}");
                let refused = refuse_while_xbox_game_runs(&discord.fake).is_err();
                assert_eq!(refused, game, "{case}");

                let own = game && owner == Owner::User;
                let asked = if own {
                    vec![Problem::GameNoticesKeys]
                } else {
                    vec![]
                };
                assert_eq!(discord.questions(), asked, "{case}");
                discord.fake.set_screen(Screen::Locked, Duration::ZERO);
                assert_eq!(discord.away(), !own, "{case}");
            }
        }
    }

    #[test]
    fn programs_of_another_user_do_not_count() {
        let riot = Pc::new(Kind::Other, &["VALORANT.exe"]);
        riot.fake.run(Running {
            owner: Owner::OtherUser,
            ..Running::new("/launcher/VALORANT.exe")
        });
        assert_eq!(riot.questions(), []);
    }

    #[test]
    fn the_user_is_away_after_five_minutes_or_with_a_locked_screen() {
        const MINUTE: Duration = Duration::from_secs(60);
        let steam = Pc::new(Kind::Steam, &["steam.exe"]);
        for (screen, idle_for, away) in [
            (Screen::Normal, Duration::ZERO, false),
            (Screen::Normal, 5 * MINUTE - Duration::from_secs(1), false),
            (Screen::Normal, 5 * MINUTE, true),
            (Screen::Locked, Duration::ZERO, true),
            (Screen::Full, 60 * MINUTE, false),
        ] {
            steam.fake.set_screen(screen, idle_for);
            assert_eq!(steam.away(), away, "{screen:?} {idle_for:?}");
        }
    }

    #[test]
    fn nobody_is_away_while_a_game_runs() {
        let locked = |kind| {
            let pc = Pc::new(kind, &["steam.exe"]);
            pc.fake.set_screen(Screen::Locked, Duration::ZERO);
            pc
        };
        assert!(!locked(Kind::Steam).steam_game(440).away());

        let named = locked(Kind::Steam);
        named.run("MTGA.exe", 0, None);
        assert!(!named.away());

        let started = locked(Kind::Steam);
        let id = started.run("steam.exe", 0, Some("Steam"));
        assert!(started.away());
        started.run("game.exe", id, Some("Game"));
        assert!(!started.away());
    }
}
