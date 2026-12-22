use raswitcher_core::error::Result;
use raswitcher_core::recipe::launcher_data::{
    ea_name, ea_picture, ea_players, field, find_ea_name, find_ea_picture, find_geforce_now_name,
    find_json_name, find_rockstar_name, find_rockstar_picture, for_players, geforce_now_name,
    is_likely_name, json_name, piece_of_geforce_now_name, rockstar_address, rockstar_fields,
    rockstar_name, rockstar_picture, without_controls,
};
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;

/// Reads a name or a picture from the files that fit these patterns.
type Read<'a> = dyn Fn(&[&str], &Files) -> Result<Option<String>> + 'a;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let list = |index: usize| -> Option<Vec<String>> {
        let list: Option<_> = serde_json::from_value(args.get(index)?.clone()).ok()?;
        Some(list.unwrap_or_default())
    };
    let account = |index: usize| -> Option<Option<(&str, &str)>> {
        let path = text(index)?;
        Some((!path.trim().is_empty()).then_some((path, text(index + 1)?)))
    };
    // Calls that look for files. The fallbacks are at this place.
    let in_files = |fallbacks: usize, read: &Read| -> Option<Value> {
        let files = Files::new(args.first()?)?;
        let mut patterns = vec![files.put_in(text(1)?)];
        patterns.extend(list(fallbacks)?.iter().map(|pattern| files.put_in(pattern)));
        let patterns: Vec<_> = patterns.iter().map(String::as_str).collect();
        Some(match read(&patterns, &files) {
            Ok(value) => json!([value.unwrap_or_default(), ""]),
            Err(error) => json!(["", error.to_string()]),
        })
    };
    let result = match (function, args.len()) {
        ("PortEAImageSource", 4) => in_files(3, &|patterns, files| {
            ea_picture(patterns, &files.put_in(text(2).unwrap()))
        })?,
        ("PortEASuggestedName", 4) => in_files(3, &|patterns, files| {
            ea_name(patterns, &files.put_in(text(2).unwrap()))
        })?,
        ("PortGeForceNowSuggestedName", 3) => {
            in_files(2, &|patterns, _| geforce_now_name(patterns))?
        }
        ("PortRockstarImageSource", 3) => in_files(2, &|patterns, _| rockstar_picture(patterns))?,
        ("PortRockstarSuggestedName", 3) => in_files(2, &|patterns, _| rockstar_name(patterns))?,
        ("PortCachedJSONValue", 6) => {
            let account = account(4)?;
            in_files(2, &|patterns, _| {
                json_name(patterns, text(3).unwrap(), account)
            })?
        }
        ("PortEaUserIDsByRecency", 2) => {
            let files = Files::new(&args[0])?;
            json!(ea_players(&files.put_in(text(1)?)))
        }
        ("PortParseCachedJSONValue", 4) => found(find_json_name(text(0)?, text(1)?, account(2)?)),
        ("PortParseEAAvatarURLForUserID", 2) => found(find_ea_picture(text(0)?, text(1)?)),
        ("PortParseEANameForUserID", 2) => found(find_ea_name(text(0)?, text(1)?)),
        ("PortParseEAAvatarURLForUserIDs", 2) => {
            found(for_players(text(0)?, &list(1)?, find_ea_picture))
        }
        ("PortParseEANameForUserIDs", 2) => found(for_players(text(0)?, &list(1)?, find_ea_name)),
        ("PortParseGeForceNowPreferredUsername", 1) => found(find_geforce_now_name(text(0)?)),
        ("PortGeforcePreferredUsernameFallback", 1) => found(piece_of_geforce_now_name(text(0)?)),
        ("PortParseRockstarAvatarURL", 1) => found(find_rockstar_picture(text(0)?)),
        ("PortRockstarAvatarURL", 1) => found(rockstar_address(text(0)?)),
        ("PortParseRockstarNickname", 1) => found(find_rockstar_name(text(0)?)),
        ("PortRockstarField", 2) => json!(rockstar_fields(text(0)?, &field(text(1)?))),
        ("PortCleanCandidateName", 1) => json!(without_controls(text(0)?)),
        ("PortIsLikelyNickname", 1) => json!(is_likely_name(text(0)?)),
        _ => return None,
    };
    Some(Ok(result))
}

fn found(value: Option<String>) -> Value {
    json!(value.unwrap_or_default())
}
