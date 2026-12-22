//! The registry values that are saved with a login, in the format of TcNo's `reg.json`.
//!
//! A recipe names one value, such as `REG:HKCU\Software\GOG.com\Galaxy:refreshToken`, or all values
//! that fit a pattern, such as `REG:HKCU\Software\Example:LastLogin_*`.
//!
//! A value that did not exist has no entry, and [`Dump::restore`] deletes it. One that was there but
//! empty has [`Entry::is_empty`]. TcNo does not note this, so in its files an entry without a text
//! also means that there was no value.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::select::registry_path;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::os::{Key, Registry, Value};
use crate::registry;

/// The saved values by the text that names them in the recipe.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(transparent)]
pub struct Dump(pub BTreeMap<String, Entry>);

/// One value, or several with their names if the recipe has a pattern.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    #[serde(rename = "v", skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The number of the type in Windows, or 0 if it is not known.
    #[serde(rename = "t", skip_serializing_if = "is_zero")]
    pub kind: u32,
    /// The value was there without any content.
    #[serde(rename = "empty", skip_serializing_if = "is_false")]
    pub is_empty: bool,
    /// The data did not fit its type, such as a text without the zero at its end. `text` has the
    /// bytes.
    #[serde(rename = "raw", skip_serializing_if = "is_false")]
    pub is_raw: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Entry>,
}

fn is_zero(kind: &u32) -> bool {
    *kind == 0
}

fn is_false(flag: &bool) -> bool {
    !flag
}

impl Dump {
    /// Older files have only the text of a value.
    pub fn parse(json: &str) -> Result<Self> {
        let failed = |error| Error::unexpected(format!("reg.json: {error}"));
        let entries: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(json).map_err(failed)?;
        let entries = entries.into_iter().map(|(place, entry)| {
            let entry = match entry {
                serde_json::Value::String(text) => Entry {
                    text,
                    ..Entry::default()
                },
                entry @ serde_json::Value::Object(_) => {
                    serde_json::from_value(entry).map_err(failed)?
                }
                _ => {
                    let problem = format!("reg.json: {place:?} is neither a text nor an object");
                    return Err(Error::unexpected(problem));
                }
            };
            Ok((place, entry))
        });
        entries.collect::<Result<_>>().map(Self)
    }

    /// The entry of a place, with or without `REG:` in front of it. It can also be among the values
    /// of a pattern.
    pub fn get(&self, place: &str) -> Option<&Entry> {
        let place = place.trim();
        let path = registry_path(place);
        let other = match path {
            Some(path) => path.to_owned(),
            None => format!("REG:{place}"),
        };
        if let Some(entry) = self.0.get(place).or_else(|| self.0.get(&other)) {
            return Some(entry);
        }
        let (key, name) = split_place(path.unwrap_or(place)).filter(|(_, name)| *name != "*")?;
        self.0.iter().find_map(|(place, entry)| {
            let place = registry_path(place).unwrap_or(place);
            let (found, pattern) = split_place(place)?;
            let fits = is_pattern(pattern) && fits(pattern, name);
            (fits && found.to_lowercase() == key.to_lowercase())
                .then(|| entry.values.get(name))
                .flatten()
        })
    }

    /// Makes a place of the recipe as it was when the login was saved. What was not there then is
    /// deleted.
    pub fn restore(&self, registry: &dyn Registry, place: &str) -> Result<()> {
        let saved = self.get(place);
        let several = split_place(registry_path(place).unwrap_or(place));
        let Some((key, pattern)) = several.filter(|(_, name)| is_pattern(name)) else {
            return saved.unwrap_or(&Entry::default()).write(registry, place);
        };
        let key = registry::parse_key(key)?;
        for (name, _) in registry.values(&key)?.unwrap_or_default() {
            if fits(pattern, &name) && saved.is_none_or(|saved| !saved.values.contains_key(&name)) {
                registry.delete_value(&key, &name)?;
            }
        }
        match saved {
            Some(saved) if !saved.values.is_empty() => saved.write(registry, place),
            _ => Ok(()),
        }
    }
}

impl Entry {
    pub fn new(value: &Value) -> Self {
        let text = registry::to_text(value);
        Self {
            is_empty: text.is_empty(),
            text,
            kind: registry::kind(value),
            is_raw: matches!(value, Value::Other { .. }),
            values: BTreeMap::new(),
        }
    }

    /// The first name in the order of the alphabet that fits.
    pub fn first_name(&self, pattern: &str) -> Option<&str> {
        let mut names = self.values.keys();
        names
            .find(|name| fsutil::name_fits(pattern, name))
            .map(String::as_str)
    }

    /// Writes the saved values to the registry. An entry without a value deletes the one that is there.
    pub fn write(&self, registry: &dyn Registry, place: &str) -> Result<()> {
        if self.values.is_empty() {
            let place = registry::parse(place)?;
            let kind = place.kind.unwrap_or(self.kind);
            return self.write_one(registry, &place.key, &place.name, kind);
        }
        let (key, pattern) =
            split_place(registry_path(place).unwrap_or(place)).ok_or_else(|| {
                Error::unexpected(format!(
                    "registry dump has values map but key {place:?} is not a valid registry path"
                ))
            })?;
        if !is_pattern(pattern) {
            return Err(Error::unexpected(format!(
                "registry dump has values map but key {place:?} must use value :* or a glob (* ? [)"
            )));
        }
        let key = registry::parse_key(key)?;
        self.values
            .iter()
            .try_for_each(|(name, entry)| entry.write_one(registry, &key, name, entry.kind))
    }

    fn write_one(&self, registry: &dyn Registry, key: &Key, name: &str, kind: u32) -> Result<()> {
        let value = if self.is_raw {
            Some(Value::Other {
                kind: self.kind,
                data: registry::parse_hex(&self.text)?,
            })
        } else if self.is_empty {
            Some(empty(kind))
        } else {
            registry::from_text(kind, &self.text)?
        };
        match value {
            Some(value) => registry.set_value(key, name, &value),
            None => registry.delete_value(key, name),
        }
    }
}

/// A value of this type without content.
fn empty(kind: u32) -> Value {
    match kind {
        registry::TEXT => Value::Text(String::new()),
        registry::EXPAND_TEXT => Value::ExpandText(String::new()),
        registry::TEXTS => Value::Texts(Vec::new()),
        registry::BINARY => Value::Binary(Vec::new()),
        kind => Value::Other {
            kind,
            data: Vec::new(),
        },
    }
}

/// The key and the name of a value.
pub fn split_place(place: &str) -> Option<(&str, &str)> {
    place
        .trim()
        .rsplit_once(':')
        .filter(|(key, name)| key.contains('\\') && !name.is_empty())
}

/// The key and the pattern, if the place names several values, but not all of a key.
pub fn split_pattern(place: &str) -> Option<(&str, &str)> {
    split_place(place).filter(|(_, name)| *name != "*" && is_pattern(name))
}

fn is_pattern(name: &str) -> bool {
    fsutil::has_pattern(name)
}

/// Whether a value belongs to the pattern. `*` also stands for names with separators in them.
fn fits(pattern: &str, name: &str) -> bool {
    pattern == "*" || fsutil::name_fits(pattern, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::Hive;
    use crate::os::fake::Fake;

    const PLACE: &str = r"REG:HKCU\Software\Example:Login";
    const PATTERN: &str = r"REG:HKCU\Software\Example:Login_*";

    fn key() -> Key {
        Key::new(Hive::CurrentUser, r"Software\Example")
    }

    fn system(values: &[(&str, Value)]) -> Fake {
        let system = Fake::new("unused");
        for (name, value) in values {
            system.set_value(&key(), name, value).unwrap();
        }
        system
    }

    /// Saves the values, writes them to a file and reads that again.
    fn saved(place: &str, values: &[(&str, Value)]) -> Dump {
        let mut dump = Dump::default();
        if split_pattern(place).is_some() {
            let named = |(name, value): &(&str, Value)| ((*name).to_owned(), Entry::new(value));
            let entry = Entry {
                values: values.iter().map(named).collect(),
                ..Entry::default()
            };
            dump.0.insert(place.into(), entry);
        } else if let [(_, value)] = values {
            dump.0.insert(place.into(), Entry::new(value));
        }
        Dump::parse(&serde_json::to_string(&dump).unwrap()).unwrap()
    }

    fn values() -> Vec<Value> {
        vec![
            Value::Text(String::new()),
            Value::ExpandText(String::new()),
            Value::Texts(Vec::new()),
            Value::Binary(Vec::new()),
            Value::Other {
                kind: 0,
                data: Vec::new(),
            },
            Value::Other {
                kind: 8,
                data: Vec::new(),
            },
            // What Windows calls a text, but without the zero at its end, and without anything.
            Value::Other {
                kind: registry::TEXT,
                data: vec![97, 0],
            },
            Value::Other {
                kind: registry::TEXT,
                data: Vec::new(),
            },
            Value::Other {
                kind: registry::DWORD,
                data: vec![1],
            },
            Value::Texts(vec![String::new()]),
            Value::Text(" ".into()),
            Value::Text(" coyote ".into()),
            Value::Text("(hex) 00".into()),
            Value::Texts(vec!["one".into(), String::new()]),
            Value::Binary(vec![0]),
            Value::Dword(0),
            Value::Qword(0),
        ]
    }

    #[test]
    fn every_value_comes_back_with_its_type_also_an_empty_one() {
        for value in values() {
            let dump = saved(PLACE, &[("Login", value.clone())]);
            for now in [vec![], vec![("Login", Value::Text("other account".into()))]] {
                let system = system(&now);
                dump.restore(&system, PLACE).unwrap();
                assert_eq!(
                    system.registry(),
                    [(key(), "Login".into(), value.clone())],
                    "{dump:?}"
                );
            }
        }
    }

    #[test]
    fn a_value_that_did_not_exist_is_deleted() {
        let system = system(&[
            ("Login", Value::Text("other account".into())),
            ("Volume", Value::Dword(5)),
        ]);
        saved(PLACE, &[]).restore(&system, PLACE).unwrap();
        assert_eq!(
            system.registry(),
            [(key(), "Volume".into(), Value::Dword(5))]
        );
    }

    #[test]
    fn a_pattern_comes_back_without_values_of_the_other_account() {
        let mut before: Vec<(&str, Value)> = vec![
            ("Login_1", Value::Text(String::new())),
            (
                "Login_2:DWORD",
                Value::Text("a name with a type in it".into()),
            ),
        ];
        let dump = saved(PATTERN, &before);
        let system = system(&[
            ("Login_1", Value::Text("other account".into())),
            ("Login_3", Value::Text("other account".into())),
            ("Volume", Value::Dword(5)),
        ]);
        dump.restore(&system, PATTERN).unwrap();
        before.push(("Volume", Value::Dword(5)));
        let now = system.values(&key()).unwrap().unwrap();
        let mut now: Vec<_> = now
            .iter()
            .map(|(name, value)| (name.as_str(), value.clone()))
            .collect();
        now.sort_by_key(|(name, _)| *name);
        assert_eq!(now, before);

        saved(PATTERN, &[]).restore(&system, PATTERN).unwrap();
        assert_eq!(
            system.registry(),
            [(key(), "Volume".into(), Value::Dword(5))]
        );
    }

    #[test]
    fn an_empty_text_from_tcno_means_that_there_was_no_value() {
        for entry in [r#""""#, "{}", r#"{"t":1}"#, r#"{"v":"","t":7}"#] {
            let system = system(&[("Login", Value::Text("other account".into()))]);
            let dump = Dump::parse(&format!(
                r#"{{"REG:HKCU\\Software\\Example:Login":{entry}}}"#
            ));
            dump.unwrap().restore(&system, PLACE).unwrap();
            assert_eq!(system.registry(), [], "{entry}");
        }
    }
}
