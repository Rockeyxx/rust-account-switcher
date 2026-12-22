//! Takes one value out of a launcher's file, and replaces one.
//!
//! A recipe names the value as `JSON_SELECT::<file>::<path>`, for example with the path
//! `Client.SavedAccountNames`.

use std::fmt::Display;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::Engine as _;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::Deserialize as _;
use serde_yaml_ng::Value as Yaml;

use super::transforms::{Pipeline, apply};
use crate::error::{Error, Result};
use crate::fsutil;

pub const JSON_SELECT: &str = "JSON_SELECT";
pub const JSON_SELECT_FIRST: &str = "JSON_SELECT_FIRST";
pub const JSON_SELECT_LAST: &str = "JSON_SELECT_LAST";
pub const JSON_EMPTY_VALUE: &str = "JSON_EMPTY_VALUE";
const YAML_SELECT: &str = "YAML_SELECT";

/// A launcher's settings are never this large.
const MAX_FILE_SIZE: u64 = 4 << 20;

// What a key of a recipe is

/// The path of a registry value without `REG:`. Nothing if it is no registry value.
pub fn registry_path(key: &str) -> Option<&str> {
    let (prefix, path) = key.trim().split_at_checked(4)?;
    prefix.eq_ignore_ascii_case("REG:").then(|| path.trim())
}

/// Whether the key begins with this word, such as [`JSON_SELECT`].
pub fn has_action(key: &str, action: &str) -> bool {
    key.trim().starts_with(action)
}

pub fn is_yaml_select(key: &str) -> bool {
    key.trim()
        .strip_prefix(YAML_SELECT)
        .is_some_and(|rest| rest.starts_with("::"))
}

/// The file and the path of `<action>::<file>::<path>`.
pub fn split_action<'a>(action: &str, key: &'a str) -> Option<(&'a str, &'a str)> {
    let rest = key.trim().strip_prefix(action)?.trim();
    rest.strip_prefix("::").unwrap_or(rest).split_once("::")
}

/// The delimiter, the file and the path of `<action><delimiter>::<file>::<path>`.
pub fn split_action_with_delimiter<'a>(
    action: &str,
    key: &'a str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let rest = key.trim().strip_prefix(action)?.trim();
    let (delimiter, rest) = rest.split_once("::")?;
    let (file, path) = rest.split_once("::")?;
    Some((delimiter, file, path))
}

// JSON

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part<'a> {
    Whole,
    /// The first element of a list, or the first part of a text with this delimiter.
    First(&'a str),
    Last(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonSelector<'a> {
    pub file: &'a str,
    pub path: &'a str,
    pub part: Part<'a>,
}

impl<'a> JsonSelector<'a> {
    pub fn parse(key: &'a str) -> Result<Self> {
        let with_part = |action, part: fn(&'a str) -> Part<'a>| {
            split_action_with_delimiter(action, key)
                .map(|(delimiter, file, path)| (file, path, part(delimiter)))
        };
        let parts = if has_action(key, JSON_SELECT_FIRST) {
            with_part(JSON_SELECT_FIRST, Part::First)
        } else if has_action(key, JSON_SELECT_LAST) {
            with_part(JSON_SELECT_LAST, Part::Last)
        } else if has_action(key, "JSON_SELECT::") {
            split_action(JSON_SELECT, key).map(|(file, path)| (file, path, Part::Whole))
        } else {
            None
        };
        parts
            .map(|(file, path, part)| Self {
                file: file.trim(),
                path: path.trim(),
                part,
            })
            .filter(|selector| !selector.file.is_empty() && !selector.path.is_empty())
            .ok_or_else(|| Error::unexpected("invalid JSON_SELECT reference"))
    }

    /// The text that the selector names. Fails if it is missing, empty or not a text.
    pub fn select(&self, json: &str) -> Result<String> {
        let json = json.strip_prefix('\u{feff}').unwrap_or(json);
        if !gjson::valid(json) {
            return Err(Error::unexpected("descriptor JSON is invalid"));
        }
        let value = json_value(json, self.path)
            .filter(|value| value.kind() != gjson::Kind::Null)
            .ok_or_else(|| Error::unexpected("descriptor JSON value is missing"))?;
        let (Part::First(delimiter) | Part::Last(delimiter)) = self.part else {
            return text_in(&value);
        };
        let is_first = matches!(self.part, Part::First(_));
        if value.kind() == gjson::Kind::Array {
            let values = value.array();
            let value = if is_first {
                values.first()
            } else {
                values.last()
            };
            return text_in(
                value.ok_or_else(|| Error::unexpected("descriptor JSON array is empty"))?,
            );
        }
        let text = text_in(&value)?;
        let delimiter = if delimiter.is_empty() { "," } else { delimiter };
        let part = if is_first {
            text.split(delimiter).next()
        } else {
            text.rsplit(delimiter).next()
        };
        match part.unwrap_or_default().trim() {
            "" => Err(Error::unexpected("descriptor JSON selected value is empty")),
            part => Ok(part.to_owned()),
        }
    }
}

fn text_in(value: &gjson::Value) -> Result<String> {
    if value.kind() != gjson::Kind::String {
        return Err(Error::unexpected("descriptor JSON value must be a string"));
    }
    match value.str().trim() {
        "" => Err(Error::unexpected("descriptor JSON value is empty")),
        text => Ok(text.to_owned()),
    }
}

/// The value at this path. Nothing if there is none.
pub fn json_value<'a>(json: &'a str, path: &'a str) -> Option<gjson::Value<'a>> {
    // The library stops at a byte order mark.
    let start = json.find(['{', '['])?;
    Some(gjson::get(&json[start..], path)).filter(gjson::Value::exists)
}

/// The value as text. A list or an object is its JSON.
pub fn json_text(value: &gjson::Value) -> String {
    let text = value.str();
    let is_plain = |text: &str| {
        let digits = text.strip_prefix('-').unwrap_or(text);
        digits.bytes().all(|b| b.is_ascii_digit())
    };
    if value.kind() == gjson::Kind::Number && !is_plain(text) {
        return value.f64().to_string();
    }
    text.to_owned()
}

/// Replaces one value, and leaves every other byte as it is. `value` is JSON. If there is no such
/// value, it is added.
pub fn replace_json(json: &str, path: &str, value: &str) -> Result<String> {
    let cannot = || Error::unexpected(format!("cannot set the JSON value {path}"));
    if let Some(found) = json_value(json, path) {
        let place = place_in(json, found.json()).ok_or_else(cannot)?;
        return Ok(replace_at(json, place, value));
    }
    // The deepest object that exists gets the rest of the path.
    let mut parts: Vec<&str> = path.split('.').collect();
    if parts
        .iter()
        .any(|part| part.is_empty() || part.contains(|c| "\\*?#|@!{}[]()\"".contains(c)))
    {
        return Err(cannot());
    }
    let mut value = value.to_owned();
    while let Some(name) = parts.pop() {
        let parent = parts.join(".");
        let found = if parts.is_empty() {
            json.find('{').map(|start| gjson::parse(&json[start..]))
        } else {
            json_value(json, &parent)
        };
        let Some(object) = found else {
            value = format!("{{{}:{value}}}", serde_json::Value::from(name));
            continue;
        };
        if object.kind() != gjson::Kind::Object {
            return Err(cannot());
        }
        let place = place_in(json, object.json()).ok_or_else(cannot)?;
        let object = json[place.clone()].trim_end();
        let inside = object.strip_suffix('}').ok_or_else(cannot)?.trim_end();
        let comma = if inside == "{" { "" } else { "," };
        let end = place.start + inside.len();
        let member = format!("{comma}{}:{value}", serde_json::Value::from(name));
        return Ok(replace_at(json, end..end, &member));
    }
    Err(cannot())
}

/// Where a part of a text is in it. Nothing if it is a text of its own.
fn place_in(text: &str, part: &str) -> Option<std::ops::Range<usize>> {
    let start = (part.as_ptr() as usize).checked_sub(text.as_ptr() as usize)?;
    let end = start + part.len();
    (end <= text.len()).then_some(start..end)
}

fn replace_at(text: &str, place: std::ops::Range<usize>, new: &str) -> String {
    format!("{}{new}{}", &text[..place.start], &text[place.end..])
}

// YAML

/// `YAML_SELECT::<file>::<path>`, with functions behind it if the recipe wants them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YamlSelector<'a> {
    /// It can stand for several files. The newest one counts.
    pub file: &'a str,
    pub path: &'a str,
    /// Such as `|jwtClaim(sub)`
    pub transforms: &'a str,
}

impl<'a> YamlSelector<'a> {
    pub fn parse(key: &'a str) -> Result<Self> {
        let key = key.trim();
        if !is_yaml_select(key) {
            return Err(Error::unexpected("not a YAML_SELECT reference"));
        }
        let pipeline = Pipeline::parse(key);
        let transforms = if pipeline.transforms.is_empty() {
            ""
        } else {
            key[pipeline.text.len()..].trim()
        };
        split_action(YAML_SELECT, pipeline.text)
            .map(|(file, path)| Self {
                file: file.trim(),
                path: path.trim(),
                transforms,
            })
            .filter(|selector| !selector.file.is_empty() && !selector.path.is_empty())
            .ok_or_else(|| Error::unexpected("invalid YAML_SELECT reference"))
    }

    /// The value in this file, after the functions. `file` is [`Self::file`] without placeholders.
    pub fn select(&self, file: &str) -> Result<String> {
        let text = read_text(&newest_yaml_file(file)?, "YAML")?;
        self.select_in(&yaml_to_json(&text)?)
    }

    fn select_in(&self, json: &str) -> Result<String> {
        let value = json_value(json, self.path)
            .filter(|value| value.kind() != gjson::Kind::Null)
            .ok_or_else(|| Error::unexpected("YAML value is missing"))?;
        match json_text(&value).trim() {
            "" => Err(Error::unexpected("YAML value is empty")),
            text => Ok(apply(&format!("{text}{}", self.transforms)).trim().into()),
        }
    }
}

/// The newest file that fits the pattern. A path without a pattern stays as it is.
pub fn newest_yaml_file(pattern: &str) -> Result<PathBuf> {
    if !fsutil::has_pattern(pattern) {
        return Ok(pattern.into());
    }
    newest_file(pattern)?.ok_or_else(|| Error::unexpected(format!("no file matches {pattern:?}")))
}

/// The newest file that fits the pattern, or the first one of several that are equally old.
pub fn newest_file(pattern: &str) -> Result<Option<PathBuf>> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for path in fsutil::find(pattern)? {
        let Some(changed) = path
            .metadata()
            .ok()
            .filter(|found| found.is_file())
            .and_then(|found| found.modified().ok())
        else {
            continue;
        };
        if newest.as_ref().is_none_or(|(time, _)| changed > *time) {
            newest = Some((changed, path));
        }
    }
    Ok(newest.map(|(_, path)| path))
}

/// The file as text. `kind` is only for the error.
pub fn read_text(path: &Path, kind: &str) -> Result<String> {
    let mut data = Vec::new();
    File::open(path)
        .map_err(Error::system(|| format!("open {kind} file")))?
        .take(MAX_FILE_SIZE + 1)
        .read_to_end(&mut data)
        .map_err(Error::system(|| format!("read {kind} file")))?;
    if data.len() as u64 > MAX_FILE_SIZE {
        return Err(Error::unexpected(format!(
            "{kind} file exceeds the size limit"
        )));
    }
    Ok(String::from_utf8(data)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()))
}

/// The first document of a YAML file as JSON, with the keys in the order of the alphabet.
pub fn yaml_to_json(text: &str) -> Result<String> {
    let value =
        read_yaml(text).map_err(|error| Error::unexpected(format!("parse YAML file: {error}")))?;
    json_from_yaml(value)
        .map(|json| json.to_string())
        .ok_or_else(|| Error::unexpected("convert YAML to JSON: not a number"))
}

fn read_yaml(text: &str) -> serde_yaml_ng::Result<Yaml> {
    // The library counts a byte order mark as a space in front of the first key.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(document) = serde_yaml_ng::Deserializer::from_str(text).next() else {
        return Ok(Yaml::Null);
    };
    let mut value = Yaml::deserialize(document)?;
    value.apply_merge()?;
    Ok(value)
}

/// Nothing for infinity, which JSON does not have.
fn json_from_yaml(value: Yaml) -> Option<serde_json::Value> {
    Some(match value {
        Yaml::Null => serde_json::Value::Null,
        Yaml::Bool(value) => value.into(),
        Yaml::Number(number) => match (number.as_u64(), number.as_i64()) {
            (Some(number), _) => number.into(),
            (_, Some(number)) => number.into(),
            _ => {
                let number = number.as_f64()?;
                // Go writes 1 and not 1.0.
                if number.fract() == 0.0 && number.abs() < 1e15 {
                    (number as i64).into()
                } else {
                    serde_json::Number::from_f64(number)?.into()
                }
            }
        },
        Yaml::String(text) => text.into(),
        Yaml::Sequence(values) => values
            .into_iter()
            .map(json_from_yaml)
            .collect::<Option<Vec<_>>>()?
            .into(),
        Yaml::Mapping(values) => values
            .into_iter()
            .map(|(key, value)| Some((key_text(&key), json_from_yaml(value)?)))
            .collect::<Option<serde_json::Map<_, _>>>()?
            .into(),
        Yaml::Tagged(tagged) => json_from_yaml(tagged.value)?,
    })
}

/// A key that is not a text, as Go writes it.
fn key_text(key: &Yaml) -> String {
    let text = |value: &dyn Display| value.to_string();
    match key {
        Yaml::String(key) => key.clone(),
        Yaml::Bool(key) => text(key),
        Yaml::Number(key) => text(key),
        Yaml::Null => "<nil>".into(),
        Yaml::Tagged(tagged) => key_text(&tagged.value),
        Yaml::Sequence(_) | Yaml::Mapping(_) => "?".into(),
    }
}

// Login tokens

/// A claim of a login token, such as `sub`, or a text with several, such as
/// `{acct.game_name}#{acct.tag_line}`. Nothing if one of them is missing or empty.
///
/// The token is not checked. It only says which login lies in the launcher's files.
pub fn token_claim(token: &str, claim: &str) -> Option<String> {
    let payload = token_payload(token)?;
    let mut claim = claim.trim();
    if !claim.contains('{') {
        return payload_text(&payload, claim);
    }
    let mut text = String::new();
    while let Some((before, rest)) = claim.split_once('{') {
        let (path, rest) = rest.split_once('}')?;
        text.push_str(before);
        text.push_str(&payload_text(&payload, path)?);
        claim = rest;
    }
    Some(text + claim)
}

/// The JSON in the middle of a login token.
pub fn token_payload(token: &str) -> Option<String> {
    const BASE64: GeneralPurpose = GeneralPurpose::new(
        &URL_SAFE,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireNone)
            .with_decode_allow_trailing_bits(true),
    );
    let payload = token.trim().split('.').nth(1)?;
    let payload = payload.trim_end_matches('=').replace(['\r', '\n'], "");
    let json = BASE64.decode(payload).ok()?;
    let json = String::from_utf8_lossy(&json).into_owned();
    gjson::valid(&json).then_some(json)
}

/// The text, number or yes and no at this path.
pub fn payload_text(payload: &str, path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let value = json_value(payload, path)?;
    if matches!(
        value.kind(),
        gjson::Kind::Null | gjson::Kind::Object | gjson::Kind::Array
    ) {
        return None;
    }
    Some(json_text(&value).trim().to_owned()).filter(|text| !text.is_empty())
}
