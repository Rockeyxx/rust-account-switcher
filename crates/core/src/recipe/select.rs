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

    /// The text that the selector names, whatever its type. A missing one is empty.
    pub fn text_in(&self, json: &str) -> String {
        let value = json_value(json, self.path);
        let text = value.as_ref().map(json_text).unwrap_or_default();
        let (Part::First(delimiter) | Part::Last(delimiter)) = self.part else {
            return text.trim().to_owned();
        };
        let is_first = matches!(self.part, Part::First(_));
        if let Some(list) = value.filter(|value| value.kind() == gjson::Kind::Array) {
            let values = list.array();
            let value = if is_first {
                values.first()
            } else {
                values.last()
            };
            if let Some(value) = value {
                return json_text(value).trim().to_owned();
            }
        }
        let delimiter = if delimiter.is_empty() { "," } else { delimiter };
        let part = if is_first {
            text.trim().split(delimiter).next()
        } else {
            text.trim().rsplit(delimiter).next()
        };
        part.unwrap_or_default().trim().to_owned()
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
            if name.bytes().all(|b| b.is_ascii_digit()) {
                // It could also be meant as the place in a list.
                return Err(cannot());
            }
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
    let Some(document) = yaml_documents(text).next() else {
        return Ok(Yaml::Null);
    };
    let mut value = Yaml::deserialize(document)?;
    value.apply_merge()?;
    Ok(value)
}

fn yaml_documents(text: &str) -> serde_yaml_ng::Deserializer<'_> {
    // The library counts a byte order mark as a space in front of the first key.
    serde_yaml_ng::Deserializer::from_str(text.strip_prefix('\u{feff}').unwrap_or(text))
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

/// Replaces one value, and leaves every other byte as it is. A missing key gets a line of its own.
///
/// Nothing if the file is written in a way that this function does not know. The caller then leaves
/// it as it is.
pub fn replace_yaml(yaml: &str, path: &str, value: &str) -> Option<String> {
    let mut wanted = single_document(yaml)?;
    if set(&mut wanted, path, value)? {
        return Some(yaml.to_owned());
    }
    let changed = write_yaml_value(yaml, path, &yaml_scalar(value))?;
    (single_document(&changed)? == wanted).then_some(changed)
}

fn single_document(yaml: &str) -> Option<Yaml> {
    // A broken file would give the same error again and again.
    let is_single = yaml_documents(yaml).take(2).count() == 1;
    is_single.then(|| read_yaml(yaml).ok())?
}

/// Says whether the value was there before.
fn set(document: &mut Yaml, path: &str, value: &str) -> Option<bool> {
    let mut place = document;
    for name in path.split('.') {
        let map = place.as_mapping_mut()?;
        place = map
            .entry(name.into())
            .or_insert_with(|| Yaml::Mapping(Default::default()));
    }
    let value = Yaml::from(value);
    Some(std::mem::replace(place, value.clone()) == value)
}

/// Without quotes if it is read as the same text then.
fn yaml_scalar(text: &str) -> String {
    let is_plain = text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && read_yaml(text).is_ok_and(|value| value == *text);
    if is_plain {
        text.to_owned()
    } else {
        serde_json::Value::from(text).to_string()
    }
}

/// Only knows keys and values that share a line. [`replace_yaml`] checks the result.
fn write_yaml_value(yaml: &str, path: &str, value: &str) -> Option<String> {
    let lines = content_lines(yaml);
    let mut inside = &lines[..];
    let mut parts = path.split('.').peekable();
    while let Some(name) = parts.next() {
        let indent = inside.first()?.indent;
        let Some(at) = inside
            .iter()
            .position(|line| line.indent == indent && line.value_of(name).is_some())
        else {
            let end = inside.last()?.end();
            return Some(insert_yaml_lines(yaml, end, indent, name, parts, value));
        };
        let line = &inside[at];
        if parts.peek().is_none() {
            let start = line.start + line.value_of(name)?;
            let old = scalar_at_start(&yaml[start..line.end()])?;
            return Some(replace_at(yaml, start..start + old.len(), value));
        }
        let children = &inside[at + 1..];
        let count = children.iter().take_while(|child| child.indent > indent);
        inside = &children[..count.count()];
    }
    None
}

/// A line of a YAML file that is neither empty nor a comment.
struct Line<'a> {
    /// Where the text after the spaces begins in the file.
    start: usize,
    indent: usize,
    text: &'a str,
}

fn content_lines(yaml: &str) -> Vec<Line<'_>> {
    let mut start = 0;
    let mut lines = Vec::new();
    for line in yaml.split_inclusive('\n') {
        let line_without_mark = line.strip_prefix('\u{feff}').unwrap_or(line);
        let text = line_without_mark.trim_start_matches(' ');
        if !text.trim().is_empty() && !text.starts_with('#') && !text.starts_with("---") {
            lines.push(Line {
                start: start + line.len() - text.len(),
                indent: line_without_mark.len() - text.len(),
                text: text.trim_end(),
            });
        }
        start += line.len();
    }
    lines
}

impl Line<'_> {
    /// Where the value begins in the text, if the line has this key.
    fn value_of(&self, name: &str) -> Option<usize> {
        let value = self.text.strip_prefix(name)?.strip_prefix(':')?;
        (value.is_empty() || value.starts_with([' ', '\t']))
            .then(|| self.text.len() - value.trim_start().len())
    }

    fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// The value without the comment behind it.
fn scalar_at_start(text: &str) -> Option<&str> {
    let len = match text.chars().next()? {
        quote @ ('"' | '\'') => text[1..].find(quote)? + 2,
        _ => text.find(" #").unwrap_or(text.len()),
    };
    Some(text[..len].trim_end())
}

fn insert_yaml_lines<'a>(
    yaml: &str,
    end: usize,
    indent: usize,
    name: &str,
    parts: impl Iterator<Item = &'a str>,
    value: &str,
) -> String {
    let newline = if yaml.contains("\r\n") { "\r\n" } else { "\n" };
    // A comment can follow in the same line.
    let end = yaml[end..]
        .find(['\r', '\n'])
        .map_or(yaml.len(), |n| end + n);
    let mut lines = format!("{newline}{:indent$}{name}:", "");
    let mut indent = indent;
    for part in parts {
        indent += 2;
        lines += &format!("{newline}{:indent$}{part}:", "");
    }
    replace_at(yaml, end..end, &format!("{lines} {value}"))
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

#[cfg(test)]
mod tests {
    use super::*;

    const UBISOFT: &str = "\
version: 1.0
user:
  # What the cross does
  closebehavior: CloseBehavior_Minimize # chosen by Grizzly
  language: 'en-US'
misc:
  - a
  - closebehavior: no
";

    fn close(yaml: &str) -> Option<String> {
        replace_yaml(yaml, "user.closebehavior", "CloseBehavior_Close")
    }

    #[test]
    fn only_the_value_changes_in_a_yaml_file() {
        for yaml in [
            UBISOFT.to_owned(),
            UBISOFT.replace('\n', "\r\n"),
            format!("\u{feff}{UBISOFT}"),
            format!("---\n{UBISOFT}"),
            UBISOFT.trim_end().to_owned(),
        ] {
            let expected = yaml.replace("CloseBehavior_Minimize", "CloseBehavior_Close");
            assert_eq!(close(&yaml).as_deref(), Some(&*expected));
            assert_eq!(close(&expected).as_deref(), Some(&*expected));
        }
    }

    #[test]
    fn quotes_of_a_yaml_value_go_with_it() {
        for old in ["'a # b'", "\"a: b\"", "''"] {
            let yaml = format!("user:\n  closebehavior: {old}  # c\n");
            let expected = "user:\n  closebehavior: CloseBehavior_Close  # c\n";
            assert_eq!(close(&yaml).as_deref(), Some(expected));
        }
        let quoted = replace_yaml("a: b", "a", "yes: \"no\"").unwrap();
        assert_eq!(quoted, r#"a: "yes: \"no\"""#);
        assert_eq!(replace_yaml("a: b", "a", "5").unwrap(), "a: \"5\"");
    }

    #[test]
    fn a_missing_yaml_key_gets_a_line() {
        for (yaml, expected) in [
            (
                "user:\n    language: en # x\nmisc: 1\n",
                "user:\n    language: en # x\n    closebehavior: CloseBehavior_Close\nmisc: 1\n",
            ),
            (
                "misc: 1",
                "misc: 1\nuser:\n  closebehavior: CloseBehavior_Close",
            ),
            (
                "user:\r\n  a:\r\n    b: 1\r\n",
                "user:\r\n  a:\r\n    b: 1\r\n  closebehavior: CloseBehavior_Close\r\n",
            ),
        ] {
            assert_eq!(close(yaml).as_deref(), Some(expected));
        }
    }

    #[test]
    fn an_unusual_yaml_file_stays_as_it_is() {
        for yaml in [
            "",
            "text",
            "- user",
            "user: 5",
            "user:",
            "user: {closebehavior: a}",
            "user:\n  closebehavior:\n    - a",
            "user:\n  closebehavior: |\n    a\n    b\n",
            "user:\n  closebehavior: a\n    b\n",
            "user:\n  closebehavior: 'a\n    b'\n",
            "user:\n  closebehavior: 'it''s'\n",
            "user:\n  closebehavior: &x a\nmisc: *x\n",
            "user:\n  closebehavior: a\n  closebehavior: b\n",
            "user:\n  closebehavior: a\n---\nb: 1\n",
            "user:\n  closebehavior: a\nmisc: \"b",
            "user:\n  \"closebehavior\": a\n",
            "misc: |\n  user:\n    closebehavior: a\n...\n",
        ] {
            assert_eq!(close(yaml), None, "{yaml:?}");
        }
    }

    #[test]
    fn only_the_value_changes_in_a_json_file() {
        let json = "\u{feff}{ \"a\" : {\r\n\t\"b\": \"x\" ,\"c\":1.0},\"d\":\"ü\" }\r\n";
        let replace = |path, value| replace_json(json, path, value).unwrap();
        assert_eq!(replace("a.b", "\"\""), json.replace("\"x\"", "\"\""));
        assert_eq!(replace("a.c", "2"), json.replace("1.0", "2"));
        assert_eq!(replace("a.e", "2"), json.replace("1.0", "1.0,\"e\":2"));
    }

    #[test]
    fn json_without_a_place_for_the_value_stays_as_it_is() {
        for (json, path) in [
            ("", "a"),
            ("[]", "a"),
            ("5", "a"),
            (r#"{"a":5}"#, "a.b"),
            (r#"{"a":[]}"#, "a.b"),
            ("{}", "a.0"),
            ("{}", "a..b"),
            ("{}", "a.#"),
            ("{", "a"),
        ] {
            assert!(replace_json(json, path, "1").is_err(), "{json} {path}");
        }
    }

    #[test]
    fn a_file_has_a_size_limit() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.json");
        let limit = usize::try_from(MAX_FILE_SIZE).unwrap();
        std::fs::write(&path, vec![b' '; limit]).unwrap();
        assert_eq!(read_text(&path, "JSON").unwrap().len(), limit);
        std::fs::write(&path, vec![b' '; limit + 1]).unwrap();
        let error = read_text(&path, "JSON").unwrap_err();
        assert_eq!(error.to_string(), "JSON file exceeds the size limit");
        assert!(read_text(folder.path(), "JSON").is_err());
    }

    /// TcNo does the same, but a recording cannot make two files at the same moment.
    #[test]
    fn the_first_of_two_equally_new_files_counts() {
        let folder = tempfile::tempdir().unwrap();
        let time = SystemTime::UNIX_EPOCH;
        for name in ["b.yaml", "a.yaml", "c.yaml"] {
            let file = File::create(folder.path().join(name)).unwrap();
            file.set_modified(time).unwrap();
        }
        let pattern = folder.path().join("*.yaml");
        let newest = newest_file(pattern.to_str().unwrap()).unwrap().unwrap();
        assert_eq!(newest.file_name().unwrap(), "a.yaml");
    }
}
