//! The games that Steam has installed, from its own files. Partly a port of TcNo's `games.go`,
//! without the names that TcNo gets from the internet.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::vdf::unescape;

/// The name stands near the top of a file of a few kilobytes.
const MOST_READ: u64 = 64 << 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    /// Steam's number for it, such as 440.
    pub number: u32,
    pub name: String,
}

/// The installed games in all libraries, by name. What cannot be read is left out, and so is what
/// has no name or is a part of Steam itself. The drive of a library can be slow or away.
pub fn installed(steam: &Path) -> Vec<Game> {
    let mut names = BTreeMap::new();
    for folder in libraries(steam) {
        let Ok(files) = fs::read_dir(folder) else {
            continue;
        };
        for file in files.flatten() {
            if let Some(number) = file.file_name().to_str().and_then(number_in)
                && let Some(name) = name_in(&file.path())
            {
                names.insert(number, name);
            }
        }
    }
    let games = names
        .into_iter()
        .map(|(number, name)| Game { number, name });
    let mut games: Vec<_> = games.filter(|game| !is_part_of_steam(game)).collect();
    games.sort_by_cached_key(|game| game.name.to_lowercase());
    games
}

/// Steam's own folder comes first. The file is searched and not parsed, so a damaged one still
/// gives what is left in it.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    static PATH: LazyLock<Regex> = LazyLock::new(|| field("path"));
    let first = steam.join("steamapps");
    let list = fs::read(first.join("libraryfolders.vdf")).unwrap_or_default();
    let mut folders = vec![first];
    for path in PATH.captures_iter(&String::from_utf8_lossy(&list)) {
        let path = unescape(path[1].trim());
        let folder = Path::new(&path).join("steamapps");
        if !path.is_empty() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The number in a name such as `appmanifest_440.acf`.
fn number_in(file: &str) -> Option<u32> {
    let file = file.to_ascii_lowercase();
    let number = file.strip_prefix("appmanifest_")?.strip_suffix(".acf")?;
    number.parse().ok()
}

fn name_in(manifest: &Path) -> Option<String> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| field("name"));
    let mut bytes = Vec::new();
    let file = File::open(manifest).ok()?;
    file.take(MOST_READ).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let name = unescape(&NAME.captures(&text)?[1]);
    let name = name.trim();
    (!name.is_empty()).then(|| name.into())
}

fn field(name: &str) -> Regex {
    let pattern = format!(r#"(?i)"{name}"\s+"((?:[^"\\]|\\.)*)""#);
    Regex::new(&pattern).expect("this is a whole pattern")
}

/// Steam installs these by itself, and nobody can play them.
fn is_part_of_steam(game: &Game) -> bool {
    static TOOL: LazyLock<Regex> = LazyLock::new(|| {
        let proton = r"Proton (\d|Experimental|Hotfix|Next|EasyAntiCheat|BattlEye)";
        Regex::new(&format!("^(Steam Linux Runtime|{proton})")).expect("this is a whole pattern")
    });
    const STEAMWORKS: u32 = 228_980;
    game.number == STEAMWORKS || TOOL.is_match(&game.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(name: &str) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"{name}\"\n}}\n")
    }

    #[test]
    fn the_games_of_all_drives_are_listed_by_name() {
        let pc = tempfile::tempdir().unwrap();
        let (steam, other) = (pc.path().join("Steam"), pc.path().join("Spiele 水母"));
        let write = |folder: &Path, file: &str, text: &[u8]| {
            fs::create_dir_all(folder.join("steamapps")).unwrap();
            fs::write(folder.join("steamapps").join(file), text).unwrap();
        };
        assert_eq!(installed(&steam), []);

        let quoted = |path: &Path| path.to_str().unwrap().replace('\\', r"\\");
        // The last part of the file is missing, and one drive is away.
        let list = format!(
            "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\"\t\t\"{}\"\n}}\n\"1\"\n{{\n\"path\"\t\t\"{}\"\n}}\n\
             \"2\"\n{{\n\"path\"\t\t\"{}\"\n\"apps\"",
            quoted(&steam),
            quoted(&other),
            quoted(&pc.path().join("away")),
        );
        write(&steam, "libraryfolders.vdf", list.as_bytes());
        for (file, name) in [
            ("appmanifest_440.acf", "Team Fortress 2"),
            ("appmanifest_10.acf", r#"half \"life\" \\ 水母"#),
            (
                "appmanifest_228980.acf",
                "Steamworks Common Redistributables",
            ),
            ("appmanifest_11.acf", "Proton 9.0 (Beta)"),
            ("appmanifest_12.acf", "Steam Linux Runtime 3.0 (sniper)"),
            ("appmanifest_13.acf", "Proton Pulse"),
            ("appmanifest_14.acf", " "),
            ("appmanifest_99999999999.acf", "No number of Steam"),
            ("appmanifest_15.acf.tmp", "Unfinished"),
        ] {
            write(&steam, file, manifest(name).as_bytes());
        }
        write(&steam, "appmanifest_16.acf", &[0; 300]);
        fs::create_dir(steam.join("steamapps").join("appmanifest_17.acf")).unwrap();
        write(
            &other,
            "appmanifest_730.acf",
            manifest("counter").as_bytes(),
        );
        // The same game in a second library, without its name.
        write(&other, "appmanifest_440.acf", manifest("").as_bytes());

        let games = installed(&steam);
        let games: Vec<_> = games.iter().map(|g| (g.number, &*g.name)).collect();
        let expected = [
            (730, "counter"),
            (10, r#"half "life" \ 水母"#),
            (13, "Proton Pulse"),
            (440, "Team Fortress 2"),
        ];
        assert_eq!(games, expected);
    }
}
