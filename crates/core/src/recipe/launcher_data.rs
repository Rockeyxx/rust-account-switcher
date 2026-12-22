//! Names and pictures from the files in which a launcher's built-in browser keeps what it has
//! loaded.
//!
//! These files are binary, with pieces of answers from the launcher's server in them. The newest file
//! counts first, because an older one can belong to another account.

use std::fs;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::SystemTime;

use regex::Regex;
use serde::de::IgnoredAny;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory as _};

use super::select::{json_text, json_value};
use crate::error::{Error, Result};
use crate::fsutil;

/// The server of the pictures that Rockstar's players choose.
const ROCKSTAR_PICTURES: &str = "prod-avatars.akamaized.net";

/// What `find` returns for the newest file in which it finds something. A file that cannot be read
/// is skipped.
fn first_value(patterns: &[&str], find: impl Fn(&str) -> Option<String>) -> Result<Option<String>> {
    let mut files = Vec::new();
    for pattern in patterns {
        files.extend(fsutil::find(pattern.trim())?);
    }
    let mut texts = newest_first(files).into_iter().filter_map(read);
    Ok(texts.find_map(|text| find(&text).map(|value| value.trim().to_owned())))
}

fn newest_first(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut files: Vec<(SystemTime, PathBuf)> = files
        .into_iter()
        .filter_map(|path| {
            let modified = path.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    // Two patterns can find the same file.
    files.dedup();
    files.into_iter().map(|(_, path)| path).collect()
}

fn read(file: PathBuf) -> Option<String> {
    let data = fs::read(file).ok()?;
    Some(String::from_utf8(data).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into()))
}

fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The name of the server, if this is an https address that every program reads in the same way.
pub fn server(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_at_checked("https://".len())?;
    let (server, _) = rest.split_once('/')?;
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let is_name = !server.is_empty() && server.chars().all(is_plain);
    (scheme.eq_ignore_ascii_case("https://") && is_name).then_some(server)
}

// Any launcher whose recipe names a path in the JSON

/// The text at `path` in the JSON that the files contain. If `account` has a path and an ID, only an
/// object with this ID counts.
pub fn json_name(
    patterns: &[&str],
    path: &str,
    account: Option<(&str, &str)>,
) -> Result<Option<String>> {
    let path = path.trim();
    let account = account.map(|(path, id)| (path.trim(), id.trim()));
    if path.is_empty() {
        let problem = "cached JSON selection requires a JSON path";
        return Err(Error::unexpected(problem));
    }
    if account.is_some_and(|(_, id)| id.is_empty()) {
        let problem = "cached JSON matching requires the current account ID";
        return Err(Error::unexpected(problem));
    }
    first_value(patterns, |text| find_json_name(text, path, account))
}

pub fn find_json_name(text: &str, path: &str, account: Option<(&str, &str)>) -> Option<String> {
    let text_at = |object: &str, path: &str| {
        json_value(object, path)
            .filter(|value| value.kind() == gjson::Kind::String)
            .map(|value| json_text(&value))
    };
    json_objects(text)
        .filter(|object| {
            account.is_none_or(|(path, id)| text_at(object, path).is_some_and(|found| found == id))
        })
        .find_map(|object| filled(&text_at(object, path)?))
}

/// All complete JSON objects in the text that are not in another one.
fn json_objects(text: &str) -> impl Iterator<Item = &str> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let start = from + text[from..].find('{')?;
            let mut values =
                serde_json::Deserializer::from_str(&text[start..]).into_iter::<IgnoredAny>();
            if let Some(Ok(_)) = values.next() {
                from = start + values.byte_offset();
                return Some(&text[start..from]);
            }
            from = start + 1;
        }
    })
}

// GeForce NOW

pub fn geforce_now_name(patterns: &[&str]) -> Result<Option<String>> {
    first_value(patterns, find_geforce_now_name)
}

pub fn find_geforce_now_name(text: &str) -> Option<String> {
    let json = &text[text.find('{')?..];
    let whole = || {
        let json: serde_json::Value = serde_json::from_str(json).ok()?;
        filled(json.get("preferred_username")?.as_str()?)
    };
    whole().or_else(|| piece_of_geforce_now_name(text))
}

/// The name from an answer with other data behind it. Each `\` is left out.
pub fn piece_of_geforce_now_name(text: &str) -> Option<String> {
    let mut rest = after(text, r#""preferred_username":""#)?.chars();
    let mut name = String::new();
    while let Some(c) = rest.next() {
        match c {
            '"' => break,
            '\\' => name.push(rest.next().unwrap_or(c)),
            c => name.push(c),
        }
    }
    filled(&name)
}

fn after<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    text.split_once(start).map(|(_, rest)| rest)
}

// EA. Its cache has answers about several players, also about friends.

/// The address of the player's picture. The caller still has to check the [`server`].
pub fn ea_picture(patterns: &[&str], user_files: &str) -> Result<Option<String>> {
    let players = ea_players(user_files);
    first_value(patterns, |text| {
        for_players(text, &players, find_ea_picture)
    })
}

pub fn ea_name(patterns: &[&str], user_files: &str) -> Result<Option<String>> {
    let players = ea_players(user_files);
    first_value(patterns, |text| for_players(text, &players, find_ea_name))
}

/// The IDs in the files `user_<number>.ini`. The player who was signed in last is the first one.
pub fn ea_players(user_files: &str) -> Vec<String> {
    let files = fsutil::find(user_files.trim()).unwrap_or_default();
    let mut players = Vec::new();
    for text in newest_first(files).into_iter().filter_map(read) {
        let player = text
            .lines()
            .filter_map(ea_player)
            .find(|player| !players.contains(player));
        players.extend(player);
    }
    players
}

fn ea_player(line: &str) -> Option<String> {
    const KEY: &str = "user.userid=";
    let (key, player) = line.trim().split_at_checked(KEY.len())?;
    key.eq_ignore_ascii_case(KEY).then(|| filled(player))?
}

/// Without a known player, the first one in the file counts.
pub fn for_players(
    text: &str,
    players: &[String],
    find: impl Fn(&str, &str) -> Option<String>,
) -> Option<String> {
    if players.is_empty() {
        return find(text, "");
    }
    players.iter().find_map(|player| find(text, player))
}

/// The start of each answer.
const EA_ANSWER: &str = r#"{"data":{"#;

pub fn find_ea_picture(text: &str, player: &str) -> Option<String> {
    let player = player.trim();
    if player.is_empty() {
        return first_large_picture(text);
    }
    let id = format!(r#""id":"{player}""#);
    let mut from = 0;
    loop {
        let answer = ea_answer_around(text, from + text[from..].find(&id)?);
        let picture = first_large_picture(&text[answer.clone()]);
        if picture.is_some() {
            return picture;
        }
        // An answer can have the ID many times.
        from = answer.end;
    }
}

fn ea_answer_around(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind(EA_ANSWER).unwrap_or(0);
    let end = text[at..]
        .find(EA_ANSWER)
        .map_or(text.len(), |next| at + next);
    start..end
}

fn first_large_picture(text: &str) -> Option<String> {
    text.match_indices(r#""large""#).find_map(|(at, _)| {
        let (address, _) = after(&text[at..], r#""path":""#)?.split_once('"')?;
        let address = address.trim().replace(r"\/", "/");
        server(&address).is_some().then_some(address)
    })
}

pub fn find_ea_name(text: &str, player: &str) -> Option<String> {
    let start = match player.trim() {
        "" => r#"{"data":{"me":"#.to_owned(),
        player => format!(r#"{{"data":{{"me":{{"id":"{player}""#),
    };
    let answer = &text[text.find(&start)?..];
    // What stands in front of the picture belongs to the same player.
    let before_picture = answer.split_once(r#""large""#).map(|(before, _)| before);
    before_picture
        .and_then(ea_name_in)
        .or_else(|| ea_name_in(answer))
}

fn ea_name_in(answer: &str) -> Option<String> {
    // Other parts, such as `personas`, have names too.
    let player = answer
        .find(r#""player":{"#)
        .map_or(answer, |at| &answer[at..]);
    [r#""displayName":""#, r#""uniqueName":""#, r#""nickname":""#]
        .into_iter()
        .find_map(|key| {
            let (name, _) = after(player, key)?.split_once('"')?;
            filled(&name.replace(r"\/", "/"))
        })
}

// Rockstar. Its cache has the account as XML.

pub fn rockstar_picture(patterns: &[&str]) -> Result<Option<String>> {
    first_value(patterns, find_rockstar_picture)
}

pub fn rockstar_name(patterns: &[&str]) -> Result<Option<String>> {
    first_value(patterns, find_rockstar_name)
}

pub fn find_rockstar_picture(text: &str) -> Option<String> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| field("AvatarUrl"));
    let chosen = rockstar_fields(text, &FIELD);
    chosen
        .iter()
        .find_map(|address| rockstar_address(address))
        .or_else(|| {
            text.split([' ', '\n', '\r', '\t', '"', '\'', '<', '>', '\0'])
                .filter(|word| word.contains(ROCKSTAR_PICTURES))
                .find_map(rockstar_address)
        })
}

/// Such as `x https://prod-avatars.akamaized.net/one.png.` without what stands around the address.
pub fn rockstar_address(text: &str) -> Option<String> {
    let start = text.to_ascii_lowercase().find("https://")?;
    let address = text[start..].trim();
    let address = address.strip_suffix('.').unwrap_or(address);
    let is_known = server(address)?.eq_ignore_ascii_case(ROCKSTAR_PICTURES);
    is_known.then(|| address.to_owned())
}

pub fn find_rockstar_name(text: &str) -> Option<String> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| field("Nickname"));
    let names = rockstar_fields(text, &FIELD);
    let mut names = names.iter().map(|name| without_controls(name));
    names.find(|name| is_likely_name(name))
}

pub fn field(tag: &str) -> Regex {
    Regex::new(&format!("(?i)<{tag}>([^<]{{1,512}})</{tag}>")).expect("the tags are plain names")
}

/// All values of a field. The ones of the account that is signed in are first.
pub fn rockstar_fields(text: &str, field: &Regex) -> Vec<String> {
    static ACCOUNT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("(?is)<RockstarAccount>.*?</RockstarAccount>").expect("this is correct")
    });
    // Some texts are saved with two bytes for each letter.
    let text = text.replace('\0', "");
    let accounts = ACCOUNT.find_iter(&text).map(|account| account.as_str());
    accounts
        .chain([text.as_str()])
        .flat_map(|part| field.captures_iter(part))
        .map(|found| found[1].to_owned())
        .collect()
}

pub fn without_controls(name: &str) -> String {
    let is_kept = |c: &char| *c >= ' ' || matches!(c, '\t' | '\n' | '\r');
    let name: String = name.trim().chars().filter(is_kept).collect();
    name.trim().to_owned()
}

pub fn is_likely_name(name: &str) -> bool {
    let name = name.trim();
    let is_letter_or_digit = |c: char| {
        c.general_category_group() == GeneralCategoryGroup::Letter
            || c.general_category() == GeneralCategory::DecimalNumber
    };
    name.len() <= 64
        && name.contains(is_letter_or_digit)
        && name
            .chars()
            .all(|c| is_letter_or_digit(c) || matches!(c, ' ' | '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Addresses that lead to another server than the one that seems to stand there.
    const HIDDEN: [&str; 8] = [
        "https://prod-avatars.akamaized.net@example.com/a.png",
        r"https://prod-avatars.akamaized.net\@example.com/a.png",
        "https://prod-avatars.akamaized.net?@example.com/a.png",
        "https://prod-avatars.akamaized.net#@example.com/a.png",
        "https://prod-avatars.akamaized.net:443@example.com/a.png",
        "https:///prod-avatars.akamaized.net/a.png",
        "https:// prod-avatars.akamaized.net/a.png",
        "https://prod-avatars.akamaized.net\t.example.com/a.png",
    ];

    #[test]
    fn only_https_addresses_with_a_plain_server_name_have_a_server() {
        let known = [
            "https://a-1.example.com/",
            "HTTPS://a-1.example.com/x@y:z",
            "https://a-1.example.com//",
        ];
        for address in known {
            assert_eq!(server(address), Some("a-1.example.com"), "{address}");
        }
        let others = [
            "",
            "https://",
            "https://a.example.com",
            "http://a.example.com/",
            "ftp://a.example.com/",
            " https://a.example.com/",
            "https://ä.example.com/",
            "https:/ü",
            "https://a.example.com:443/",
        ];
        for address in others.into_iter().chain(HIDDEN) {
            assert_eq!(server(address), None, "{address}");
        }
    }

    #[test]
    fn a_rockstar_picture_comes_only_from_the_known_server() {
        let others = [
            "http://prod-avatars.akamaized.net/a.png",
            "https://prod-avatars.akamaized.net",
            "https://prod-avatars.akamaized.net:443/a.png",
            "https://prod-avatars.akamaized.net.example.com/a.png",
            "https://a.prod-avatars.akamaized.net/a.png",
            "https://example.com/prod-avatars.akamaized.net/a.png",
            "http://x.example.com/https://example.com/?prod-avatars.akamaized.net",
        ];
        let good = "https://prod-avatars.akamaized.net/good.png";
        for address in others.into_iter().chain(HIDDEN) {
            assert_eq!(rockstar_address(address), None, "{address}");
            let chosen = format!("<AvatarUrl>{address}</AvatarUrl>");
            assert_eq!(find_rockstar_picture(&chosen), None, "{address}");
            // The next address in the file is still found.
            let found = find_rockstar_picture(&format!("{chosen} {good} "));
            assert_eq!(found.as_deref(), Some(good), "{address}");
        }
    }

    #[test]
    fn an_ea_picture_without_a_safe_address_is_skipped() {
        let good = "https://a.example.com/good.png";
        for address in HIDDEN.into_iter().chain(["http://a.example.com/a.png"]) {
            let picture = |address| format!(r#""large":{{"path":"{address}"}}"#);
            let text = format!(r#"{{"id":"1",{},{}}}"#, picture(address), picture(good));
            for player in ["", "1"] {
                let found = find_ea_picture(&text, player);
                assert_eq!(found.as_deref(), Some(good), "{address}");
            }
        }
    }

    /// This took minutes when the answer was searched again for each ID in it.
    #[test]
    fn a_player_can_stand_in_an_answer_many_times() {
        let players = r#"{"id":"1"},"#.repeat(100_000);
        let picture = r#""large":{"path":"https://a.example.com/1.png"}"#;
        let text = format!(r#"{EA_ANSWER}"list":[{players}]}}}}{EA_ANSWER}"id":"1",{picture}}}}}"#);
        let found = find_ea_picture(&text, "1");
        assert_eq!(found.as_deref(), Some("https://a.example.com/1.png"));
    }

    #[test]
    fn a_folder_with_the_name_of_a_cache_file_is_skipped() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("data_1")).unwrap();
        fs::write(folder.path().join("data_2"), br#"{"a":" x "}"#).unwrap();
        let pattern = folder.path().join("data_*");
        // Both patterns find the same file.
        let patterns = [pattern.to_str().unwrap(), " ", pattern.to_str().unwrap()];
        assert_eq!(json_name(&patterns, "a", None).unwrap().unwrap(), "x");
        assert_eq!(json_name(&patterns, "b", None).unwrap(), None);
    }
}
