//! Steam's text files. A change replaces only the bytes that it is about, so everything else in the
//! file stays as Steam has written it.
//!
//! A port of `steamvdf` from [steam-go](https://github.com/Jleagle/steam-go), for text only, and of
//! TcNo's `vdfsafe`.

use std::ops::Range;

use crate::error::{Error, Result};

/// Steam's files have a handful of levels.
const DEEPEST: usize = 1000;
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";
const ESCAPES: [(char, char); 5] = [
    ('\\', '\\'),
    ('"', '"'),
    ('\n', 'n'),
    ('\r', 'r'),
    ('\t', 't'),
];

/// A file that could be read without an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    bytes: Vec<u8>,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: Value,
    /// From the first quote of the key to the last quote or brace of the value.
    place: Range<usize>,
    /// The value with its quotes or braces.
    value_place: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Section(Vec<Entry>),
}

impl Entry {
    pub fn text(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            Value::Section(_) => None,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        match &self.value {
            Value::Text(_) => &[],
            Value::Section(entries) => entries,
        }
    }
}

/// The entries that count. If a key is there twice, the later value takes the place of the earlier
/// one.
pub fn without_repeated(entries: &[Entry]) -> Vec<&Entry> {
    let mut found: Vec<&Entry> = Vec::new();
    for entry in entries {
        match found.iter_mut().find(|earlier| earlier.key == entry.key) {
            Some(earlier) => *earlier = entry,
            None => found.push(entry),
        }
    }
    found
}

/// New text for a part of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    place: Range<usize>,
    text: String,
}

impl Document {
    pub fn parse(bytes: impl Into<Vec<u8>>) -> Result<Self> {
        let bytes = bytes.into();
        let entries = Reader::new(&bytes).entries()?;
        let nothing_but_zeros = entries.is_empty() && bytes.contains(&0);
        if nothing_but_zeros || without_repeated(&entries).len() > 1 {
            return Err(damaged());
        }
        Ok(Self { bytes, entries })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The one section that holds everything else. Nothing if the file is empty.
    pub fn root(&self) -> Option<&Entry> {
        self.entries.last()
    }

    /// The file with these changes, which must not touch each other.
    pub fn with(&self, mut changes: Vec<Change>) -> Result<Self> {
        changes.sort_by_key(|change| change.place.start);
        let mut bytes = Vec::with_capacity(self.bytes.len());
        let mut done = 0;
        let unusable = || Error::unexpected("two changes at one place, or one of another file");
        for Change { place, text } in changes {
            let between = self.bytes.get(done..place.start).ok_or_else(unusable)?;
            bytes.extend_from_slice(between);
            bytes.extend_from_slice(text.as_bytes());
            done = place.end;
        }
        bytes.extend_from_slice(self.bytes.get(done..).ok_or_else(unusable)?);
        Self::parse(bytes)
    }

    /// Whether `Entry::set` with the same text would leave the file as it is. It would not if Steam
    /// has cut a letter in half, or has written it in another way.
    pub fn is_exact(&self, entry: &Entry) -> bool {
        let bytes = self.bytes.get(entry.value_place.clone());
        let same = |text| bytes == Some(quoted(text).as_bytes());
        entry.text().is_some_and(same)
    }

    /// Takes an entry out, with its line if nothing else is on it.
    pub fn remove(&self, entry: &Entry) -> Change {
        let before = self.blanks_before(entry.place.start);
        let mut end = entry.place.end;
        while matches!(self.bytes.get(end), Some(b' ' | b'\t' | b'\r')) {
            end += 1;
        }
        let place = match self.bytes.get(end) {
            Some(b'\n') if self.starts_line(before) => before..end + 1,
            _ => entry.place.clone(),
        };
        let text = String::new();
        Change { place, text }
    }

    /// Adds a text at the end of a section.
    pub fn add_text(&self, section: &Entry, key: &str, value: &str) -> Change {
        self.add(section, |indent, end| line(indent, key, value) + end)
    }

    /// Adds a section with these texts at the end of another one. Empty texts are left out.
    pub fn add_section(&self, section: &Entry, key: &str, texts: &[(&str, &str)]) -> Change {
        self.add(section, |indent, end| {
            let mut text = format!("{indent}\"{}\"{end}{indent}{{{end}", escape(key));
            for (key, value) in texts.iter().filter(|(_, value)| !value.is_empty()) {
                text += &line(&format!("{indent}\t"), key, value);
                text += end;
            }
            text + indent + "}" + end
        })
    }

    /// `write` gets the blanks at the start of the new line, and the end of a line.
    fn add(&self, section: &Entry, write: impl FnOnce(&str, &str) -> String) -> Change {
        let end = if self.bytes.windows(2).any(|pair| pair == b"\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let brace = section.value_place.end - 1;
        let start = self.blanks_before(brace);
        let blanks = String::from_utf8_lossy(&self.bytes[start..brace]);
        let text = write(&format!("{blanks}\t"), end);
        if self.starts_line(start) {
            let place = start..start;
            Change { place, text }
        } else {
            let (place, text) = (brace..brace, format!("{end}{text}"));
            Change { place, text }
        }
    }

    /// Where the blanks in front of this place begin.
    fn blanks_before(&self, place: usize) -> usize {
        let before = &self.bytes[..place];
        let text = before.iter().rposition(|b| !matches!(b, b' ' | b'\t'));
        text.map_or(0, |at| at + 1)
    }

    fn starts_line(&self, place: usize) -> bool {
        place == 0 || self.bytes[place - 1] == b'\n'
    }
}

impl Entry {
    /// Replaces the value.
    pub fn set(&self, text: &str) -> Change {
        Change {
            place: self.value_place.clone(),
            text: quoted(text),
        }
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

fn line(indent: &str, key: &str, value: &str) -> String {
    format!("{indent}{}\t\t{}", quoted(key), quoted(value))
}

fn damaged() -> Error {
    Error::unexpected("not a text file of Steam, or a damaged one")
}

pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match ESCAPES.iter().find(|(plain, _)| *plain == c) {
            Some((_, letter)) => escaped.extend(['\\', *letter]),
            None => escaped.push(c),
        }
    }
    escaped
}

/// A backslash in front of any other letter stays, as in `steamapps\sourcemods`.
pub fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let escaped = (c == '\\')
            .then(|| chars.peek())
            .flatten()
            .and_then(|next| ESCAPES.iter().find(|(_, letter)| letter == next));
        match escaped {
            Some((meant, _)) => {
                plain.push(*meant);
                chars.next();
            }
            None => plain.push(c),
        }
    }
    plain
}

enum Token {
    /// The text without its quotes.
    Text(Range<usize>),
    Open,
    Close,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// A section whose closing brace has not come yet.
struct OpenSection {
    key: String,
    start: usize,
    brace: usize,
    /// The entries in front of this section, in the section around it.
    before: Vec<Entry>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let at = if bytes.starts_with(BYTE_ORDER_MARK) {
            BYTE_ORDER_MARK.len()
        } else {
            0
        };
        // Steam may end a text with a zero. Anywhere else it means that this is no text, or that
        // the PC has lost power while the file was written.
        let bytes = bytes.strip_suffix(b"\0").unwrap_or(bytes);
        Self { bytes, at }
    }

    fn entries(mut self) -> Result<Vec<Entry>> {
        if self.bytes.contains(&0) {
            return Err(damaged());
        }
        let mut open: Vec<OpenSection> = Vec::new();
        let mut entries = Vec::new();
        while let Some((start, token)) = self.next()? {
            let key = match token {
                Token::Text(place) => self.text(place),
                Token::Open => return Err(damaged()),
                Token::Close => {
                    let section = open.pop().ok_or_else(damaged)?;
                    let inside = std::mem::replace(&mut entries, section.before);
                    entries.push(Entry {
                        key: section.key,
                        value: Value::Section(inside),
                        place: section.start..self.at,
                        value_place: section.brace..self.at,
                    });
                    continue;
                }
            };
            match self.next()?.ok_or_else(damaged)? {
                (value_start, Token::Text(place)) => entries.push(Entry {
                    key,
                    value: Value::Text(self.text(place)),
                    place: start..self.at,
                    value_place: value_start..self.at,
                }),
                (brace, Token::Open) if open.len() < DEEPEST => open.push(OpenSection {
                    key,
                    start,
                    brace,
                    before: std::mem::take(&mut entries),
                }),
                _ => return Err(damaged()),
            }
        }
        if open.is_empty() {
            Ok(entries)
        } else {
            Err(damaged())
        }
    }

    /// The next token and where it begins. Afterwards `at` is behind it.
    fn next(&mut self) -> Result<Option<(usize, Token)>> {
        while let Some(byte) = self.bytes.get(self.at) {
            let start = self.at;
            self.at += 1;
            let token = match byte {
                b'"' => {
                    self.skip_text()?;
                    Token::Text(start + 1..self.at - 1)
                }
                b'{' => Token::Open,
                b'}' => Token::Close,
                // A comment, `#include` or `#base`
                b'/' | b'#' => {
                    let rest = self.bytes[self.at..].iter();
                    self.at += rest.take_while(|byte| **byte != b'\n').count();
                    continue;
                }
                b' ' | b'\t' | b'\r' | b'\n' => continue,
                _ => return Err(damaged()),
            };
            return Ok(Some((start, token)));
        }
        Ok(None)
    }

    /// Goes behind the closing quote.
    fn skip_text(&mut self) -> Result<()> {
        loop {
            let byte = self.bytes.get(self.at).ok_or_else(damaged)?;
            self.at += if *byte == b'\\' { 2 } else { 1 };
            if *byte == b'"' {
                return Ok(());
            }
        }
    }

    fn text(&self, place: Range<usize>) -> String {
        unescape(&String::from_utf8_lossy(&self.bytes[place]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\"users\" // all of them\r\n{\r\n\t\"1\"\r\n\t{\r\n\t\t\"Name\"  \"Gri\\\"zzly\"\r\n\t\t\"New\"\t\t\"\"\r\n\t}\r\n\t\"2\" { \"Name\" \"x\" }\r\n}\r\n";

    fn document() -> Document {
        Document::parse(FILE).unwrap()
    }

    fn rows(document: &Document) -> &[Entry] {
        document.root().unwrap().entries()
    }

    fn changed(document: &Document, changes: Vec<Change>) -> String {
        String::from_utf8(document.with(changes).unwrap().bytes).unwrap()
    }

    #[test]
    fn only_the_changed_value_is_different() {
        let document = document();
        let name = &rows(&document)[0].entries()[0];
        assert_eq!(name.text(), Some("Gri\"zzly"));
        assert_eq!(
            changed(&document, vec![name.set(r#"a\"b"#)]),
            FILE.replace(r#""Gri\"zzly""#, r#""a\\\"b""#)
        );
        assert_eq!(changed(&document, vec![]), FILE);
    }

    #[test]
    fn an_entry_leaves_with_its_line() {
        let document = document();
        let [first, second] = rows(&document) else {
            panic!("two rows")
        };
        assert_eq!(
            changed(&document, vec![document.remove(first)]),
            "\"users\" // all of them\r\n{\r\n\t\"2\" { \"Name\" \"x\" }\r\n}\r\n"
        );
        // The rest of its line stays.
        let name = document.remove(&second.entries()[0]);
        assert_eq!(
            changed(&document, vec![name]),
            FILE.replace("{ \"Name\" \"x\" }", "{  }")
        );
        let everything = document.remove(document.root().unwrap());
        assert_eq!(changed(&document, vec![everything]), "");
    }

    #[test]
    fn a_new_entry_looks_like_its_neighbors() {
        let document = document();
        let root = document.root().unwrap();
        let changes = vec![
            document.add_section(root, "3", &[("Name", "C:\\"), ("Empty", "")]),
            document.add_text(&rows(&document)[0], "Mark", "1"),
        ];
        let expected = FILE
            .replace(
                "\t\t\"New\"\t\t\"\"\r\n",
                "\t\t\"New\"\t\t\"\"\r\n\t\t\"Mark\"\t\t\"1\"\r\n",
            )
            .replace(
                "\"x\" }\r\n",
                "\"x\" }\r\n\t\"3\"\r\n\t{\r\n\t\t\"Name\"\t\t\"C:\\\\\"\r\n\t}\r\n",
            );
        assert_eq!(changed(&document, changes), expected);
    }

    #[test]
    fn a_section_on_one_line_can_get_an_entry() {
        let document = document();
        let with = document.with(vec![document.add_text(&rows(&document)[1], "Mark", "1")]);
        let with = with.unwrap();
        let row = &rows(&with)[1];
        let texts: Vec<_> = row.entries().iter().map(|e| (&*e.key, e.text())).collect();
        assert_eq!(texts, [("Name", Some("x")), ("Mark", Some("1"))]);
    }

    #[test]
    fn bytes_that_are_no_text_stay() {
        let mut bytes = b"\xef\xbb\xbf\"a\" { \"name\" \"cut \xf0\x9f\" \"mark\" \"0\" }".to_vec();
        let document = Document::parse(bytes.clone()).unwrap();
        let [name, mark] = document.root().unwrap().entries() else {
            panic!("two texts")
        };
        assert!(document.is_exact(mark) && !document.is_exact(name));
        let new = document.with(vec![mark.set("1")]).unwrap();
        let at = bytes.len() - 4;
        bytes[at] = b'1';
        assert_eq!(new.bytes(), bytes);
    }

    #[test]
    fn a_file_of_zeros_is_damaged() {
        for bytes in [&[0; 64][..], b"\"a\" {\0\0\0\0", b"\0\0", b"\0"] {
            assert!(matches!(Document::parse(bytes), Err(Error::Unexpected(_))));
        }
    }

    #[test]
    fn changes_that_do_not_fit_are_refused() {
        let document = document();
        let row = &rows(&document)[0];
        let changes = vec![document.remove(row), row.entries()[0].set("x")];
        assert!(document.with(changes).is_err());
        let shorter = Document::parse("\"a\" \"b\"").unwrap();
        assert!(shorter.with(vec![document.remove(row)]).is_err());
    }
}
