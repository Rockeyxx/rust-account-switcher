//! Reads one value from a SQLite database of a launcher, and never changes it.
//!
//! It knows only the part of the format that the recipes need. The file belongs to another program,
//! so every length and place in it is checked, and anything unknown is an error.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};

const HEADER_SIZE: usize = 100;

/// The value of the first row that fits. Empty if there is none, or if it has no value.
pub fn read(database: &str, query: &str) -> Result<String> {
    let query = Query::parse(query)?;
    let mut database = Database::open(database)?;
    let table = database.table(&query.table)?;
    let column = |name: &str| {
        table
            .column(name)
            .ok_or_else(|| broken(format!("table {:?} has no column {name:?}", query.table)))
    };
    let (wanted, condition) = (column(&query.column)?, column(&query.condition)?);
    let expected = query.value.for_column(table.columns[condition].affinity);
    let found = database.find_row(table.root, |id, row| {
        let fits = table.value(&row, condition, id).equals(&expected);
        Ok(fits.then(|| table.value(&row, wanted, id).to_text()))
    })?;
    Ok(found.unwrap_or_default())
}

fn broken(what: impl Into<String>) -> Error {
    Error::unexpected(what)
}

// The query

/// `SELECT <column> FROM <table> WHERE <condition> = <value>`, the only kind that is supported.
#[derive(Debug, PartialEq, Eq)]
pub struct Query {
    pub column: String,
    pub table: String,
    /// The column that has to have the value.
    pub condition: String,
    pub value: Literal,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Literal {
    Quoted(String),
    Number(String),
}

impl Query {
    pub fn parse(text: &str) -> Result<Self> {
        static QUERY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r"(?is)^SELECT(?-u:\s)+(?-u:(\w+)\s+)FROM(?-u:\s+(\w+)\s+)WHERE",
                r"(?-u:\s+(\w+)\s*=\s*)('(?:[^']|'')*'|(?-u:-?\d+(?:\.\d+)?))(?-u:\s)*;?$",
            ))
            .expect("a correct expression")
        });
        let parts = QUERY
            .captures(text.trim())
            .ok_or_else(|| broken(format!("unsupported query {text:?}")))?;
        let value = &parts[4];
        let quoted = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\''));
        Ok(Self {
            column: parts[1].to_owned(),
            table: parts[2].to_owned(),
            condition: parts[3].to_owned(),
            value: match quoted {
                Some(text) => Literal::Quoted(text.replace("''", "'")),
                None => Literal::Number(value.to_owned()),
            },
        })
    }
}

impl Literal {
    /// SQLite converts the value to the type of the column before it compares them.
    fn for_column(&self, affinity: Affinity) -> Value {
        let (text, is_number) = match self {
            Self::Quoted(text) => (text, !matches!(affinity, Affinity::Text | Affinity::Blob)),
            Self::Number(text) => (text, affinity != Affinity::Text),
        };
        let number = || match text.parse() {
            Ok(number) => Some(Value::Integer(number)),
            Err(_) => text.parse().ok().map(Value::Real),
        };
        is_number
            .then(number)
            .flatten()
            .unwrap_or_else(|| Value::Text(text.clone().into_bytes()))
    }
}

// Tables

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Affinity {
    Integer,
    Text,
    Blob,
    Real,
    Numeric,
}

impl Affinity {
    /// The rules of SQLite, in their order.
    pub fn of(declared: &str) -> Self {
        let declared = declared.to_uppercase();
        let has = |words: &[&str]| words.iter().any(|word| declared.contains(word));
        if has(&["INT"]) {
            Self::Integer
        } else if has(&["CHAR", "CLOB", "TEXT"]) {
            Self::Text
        } else if has(&["BLOB"]) || declared.is_empty() {
            Self::Blob
        } else if has(&["REAL", "FLOA", "DOUB"]) {
            Self::Real
        } else {
            Self::Numeric
        }
    }
}

#[derive(Debug)]
pub struct Table {
    root: u64,
    pub columns: Vec<Column>,
    /// The place of an `INTEGER PRIMARY KEY`. The row does not have its value, because it is the
    /// number of the row.
    pub id_column: Option<usize>,
}

#[derive(Debug)]
pub struct Column {
    pub name: String,
    pub affinity: Affinity,
}

impl Table {
    /// Reads the columns from the text that created the table.
    pub fn parse(root: u64, sql: &str) -> Result<Self> {
        static CONSTRAINT: LazyLock<Regex> = LazyLock::new(|| {
            let words = "PRIMARY|NOT|NULL|UNIQUE|CHECK|DEFAULT|COLLATE|REFERENCES|GENERATED|AS";
            Regex::new(&format!(r"(?i)(?-u:\b)({words})(?-u:\b)")).expect("a correct expression")
        });
        static PRIMARY_KEY: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)PRIMARY(?-u:\s)+KEY").expect("a correct expression"));
        let (Some(open), Some(close)) = (sql.find('('), sql.rfind(')')) else {
            return Err(broken("unparsable CREATE TABLE"));
        };
        let Some(definitions) = sql.get(open + 1..close) else {
            return Err(broken("unparsable CREATE TABLE"));
        };
        if sql[close..].to_uppercase().contains("WITHOUT ROWID") {
            return Err(broken("WITHOUT ROWID tables are not supported"));
        }
        let mut table = Self {
            root,
            columns: Vec::new(),
            id_column: None,
        };
        for definition in split_definitions(definitions) {
            let (name, rest) = split_name(definition.trim());
            let is_constraint = ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"]
                .iter()
                .any(|word| name.eq_ignore_ascii_case(word));
            if name.is_empty() || is_constraint {
                continue;
            }
            let end = CONSTRAINT
                .find(rest)
                .map_or(rest.len(), |found| found.start());
            let declared = rest[..end].trim();
            if declared.eq_ignore_ascii_case("INTEGER") && PRIMARY_KEY.is_match(rest) {
                table.id_column = Some(table.columns.len());
            }
            table.columns.push(Column {
                name: name.to_owned(),
                affinity: Affinity::of(declared),
            });
        }
        if table.columns.is_empty() {
            return Err(broken("CREATE TABLE has no columns"));
        }
        Ok(table)
    }

    fn column(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| column.name.eq_ignore_ascii_case(name))
    }

    /// An old row does not have a column that was added later.
    fn value(&self, row: &[Value], column: usize, id: i64) -> Value {
        match row.get(column) {
            Some(Value::Null) if self.id_column == Some(column) => Value::Integer(id),
            value => value.cloned().unwrap_or(Value::Null),
        }
    }
}

/// Splits at the commas that are not in quotes or brackets.
pub fn split_definitions(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut quote) = (0, 0, None);
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (Some(end), _) if c == end => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"' | '`') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The name of a column without its quotes, and the text behind it.
pub fn split_name(definition: &str) -> (&str, &str) {
    for (open, close) in [('"', '"'), ('`', '`'), ('[', ']')] {
        if let Some(rest) = definition.strip_prefix(open) {
            let (name, rest) = rest.split_once(close).unwrap_or_default();
            return (name, rest.trim());
        }
    }
    let (name, rest) = definition
        .split_once([' ', '\t', '\r', '\n'])
        .unwrap_or((definition, ""));
    (name, rest.trim())
}

// Values

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

impl Value {
    fn equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => false,
            (Self::Integer(a), Self::Real(b)) | (Self::Real(b), Self::Integer(a)) => {
                *a as f64 == *b
            }
            _ => self == other,
        }
    }

    pub fn to_text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Integer(number) => number.to_string(),
            Self::Real(number) => real_to_text(*number),
            Self::Text(bytes) | Self::Blob(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }
}

/// Such as `0.5` and `1e+21`.
fn real_to_text(number: f64) -> String {
    let short = format!("{number:e}");
    let Some((digits, exponent)) = short.split_once('e') else {
        return if number == f64::INFINITY {
            "+Inf".into()
        } else {
            short.replace("inf", "Inf")
        };
    };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    // TcNo writes it like this from a million on.
    if (-4..6).contains(&exponent) {
        return number.to_string();
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{digits}e{sign}{:02}", exponent.abs())
}

/// Splits the bytes of a row into its values.
pub fn read_row(row: &[u8]) -> Result<Vec<Value>> {
    let no_header = || broken("bad record header");
    let (length, mut at) = read_varint(row).ok_or_else(no_header)?;
    let length = usize::try_from(length).map_err(|_| no_header())?;
    if length < at || length > row.len() {
        return Err(no_header());
    }
    let (header, mut rest) = row.split_at(length);
    let mut kinds = Vec::new();
    while at < length {
        let (kind, size) = read_varint(&header[at..])
            .filter(|(kind, _)| *kind >= 0)
            .ok_or_else(|| broken("bad serial type"))?;
        kinds.push(kind);
        at += size;
    }
    kinds
        .into_iter()
        .map(|kind| read_value(kind, &mut rest))
        .collect()
}

/// Takes a value of this kind from the beginning of the bytes.
fn read_value(kind: i64, bytes: &mut &[u8]) -> Result<Value> {
    let mut take = |length: i64, what: &str| -> Result<&[u8]> {
        let (taken, rest) = usize::try_from(length)
            .ok()
            .and_then(|length| bytes.split_at_checked(length))
            .ok_or_else(|| broken(format!("truncated {what}")))?;
        *bytes = rest;
        Ok(taken)
    };
    Ok(match kind {
        0 => Value::Null,
        1..=6 => {
            let length = [1, 2, 3, 4, 6, 8][kind as usize - 1];
            let bytes = take(length, "integer")?;
            let sign = if bytes[0] & 0x80 == 0 { 0 } else { -1 };
            let add = |number, byte: &u8| number << 8 | i64::from(*byte);
            Value::Integer(bytes.iter().fold(sign, add))
        }
        7 => {
            let bytes = take(8, "float")?.try_into().expect("eight bytes");
            Value::Real(f64::from_be_bytes(bytes))
        }
        8 | 9 => Value::Integer(kind - 8),
        12.. => {
            let bytes = take((kind - 12) / 2, "blob or text")?.to_vec();
            if kind % 2 == 1 {
                Value::Text(bytes)
            } else {
                Value::Blob(bytes)
            }
        }
        _ => return Err(broken(format!("reserved serial type {kind}"))),
    })
}

/// A number of one to nine bytes, and how many it has.
pub fn read_varint(bytes: &[u8]) -> Option<(i64, usize)> {
    let mut number = 0_u64;
    for (index, byte) in bytes.iter().take(8).enumerate() {
        number = number << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some((number as i64, index + 1));
        }
    }
    let last = *bytes.get(8)?;
    Some(((number << 8 | u64::from(last)) as i64, 9))
}

// The file

struct Database {
    file: File,
    page_size: usize,
    /// The bytes of a page that SQLite uses. An extension can keep some at the end.
    usable: usize,
    size: u64,
}

impl Database {
    fn open(path: &str) -> Result<Self> {
        let mut file = File::open(path).map_err(Error::system(|| "open database"))?;
        let size = file
            .metadata()
            .map_err(Error::system(|| "open database"))?
            .len();
        let mut header = [0; HEADER_SIZE];
        file.read_exact(&mut header)
            .map_err(Error::system(|| "read header"))?;
        if !header.starts_with(b"SQLite format 3\0") {
            return Err(broken("not a sqlite database"));
        }
        let page_size = match number_at(&header, 16) {
            1 => 65536,
            size => size,
        };
        if page_size < 512 || !page_size.is_power_of_two() {
            return Err(broken(format!("bad page size {page_size}")));
        }
        let usable = page_size - usize::from(header[20]);
        if usable < 480 {
            return Err(broken(format!("bad usable page size {usable}")));
        }
        match header[19] {
            1 if journal_waits(&format!("{path}-journal")) => {
                return Err(broken(
                    "sqlite database has pending writes in a hot rollback journal",
                ));
            }
            2 if log_waits(&format!("{path}-wal"), page_size) => {
                return Err(broken(
                    "sqlite database has pending writes in a non-empty write-ahead log",
                ));
            }
            0..=2 => {}
            format => return Err(broken(format!("unsupported read format {format}"))),
        }
        if size < page_size as u64 {
            return Err(broken("truncated database"));
        }
        Ok(Self {
            file,
            page_size,
            usable,
            size,
        })
    }

    fn page(&mut self, number: u64) -> Result<Vec<u8>> {
        let pages = self.size / self.page_size as u64;
        if number == 0 || number > pages {
            return Err(broken(format!("page {number} out of range (1-{pages})")));
        }
        let mut page = vec![0; self.page_size];
        let start = (number - 1) * self.page_size as u64;
        self.file
            .seek(SeekFrom::Start(start))
            .and_then(|_| self.file.read_exact(&mut page))
            .map_err(Error::system(|| format!("read page {number}")))?;
        page.truncate(self.usable);
        Ok(page)
    }

    fn table(&mut self, name: &str) -> Result<Table> {
        // The first page has the list of the tables: kind, name, name, first page, text.
        self.find_row(1, |_, row| {
            let [kind, found, _, root, sql, ..] = &row[..] else {
                return Ok(None);
            };
            if !kind.to_text().eq_ignore_ascii_case("table")
                || !found.to_text().eq_ignore_ascii_case(name)
            {
                return Ok(None);
            }
            let root = match root {
                Value::Integer(root) if *root > 0 => root.unsigned_abs(),
                _ => return Err(broken(format!("table {name:?} has no root page"))),
            };
            Table::parse(root, &sql.to_text()).map(Some)
        })?
        .ok_or_else(|| broken(format!("no table {name:?}")))
    }

    /// Goes through the rows of a table until the function returns something. The rows come in the
    /// same order as in TcNo, which begins near the end.
    fn find_row<T>(
        &mut self,
        root: u64,
        mut check: impl FnMut(i64, Vec<Value>) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        let mut seen = HashSet::new();
        let mut waiting = vec![root];
        while let Some(number) = waiting.pop() {
            if !seen.insert(number) {
                return Err(broken(format!("page {number} revisited")));
            }
            let page = self.page(number)?;
            let start = if number == 1 { HEADER_SIZE } else { 0 };
            let (cells, has_rows) = match page[start] {
                0x0d => (start + 8, true),
                0x05 => (start + 12, false),
                kind => {
                    return Err(broken(format!(
                        "page {number} is not a table b-tree page (type {kind})"
                    )));
                }
            };
            let count = number_at(&page, start + 3);
            if cells + count * 2 > page.len() {
                return Err(broken(format!("page {number} cell array out of range")));
            }
            if !has_rows {
                waiting.extend(page_number_at(&page, start + 8));
            }
            for cell in 0..count {
                let at = number_at(&page, cells + cell * 2);
                if at < cells || at >= page.len() {
                    return Err(broken(format!(
                        "page {number} cell {cell} pointer {at} out of range"
                    )));
                }
                if !has_rows {
                    waiting.push(
                        page_number_at(&page, at).ok_or_else(|| {
                            broken(format!("page {number} cell {cell} truncated"))
                        })?,
                    );
                    continue;
                }
                let (id, row) = self
                    .row(&page[at..])
                    .map_err(|error| broken(format!("page {number} cell {cell}: {error}")))?;
                if let Some(found) = check(id, read_row(&row)?)? {
                    return Ok(Some(found));
                }
            }
        }
        Ok(None)
    }

    /// The number and the bytes of a row. A long one goes on in other pages.
    fn row(&mut self, cell: &[u8]) -> Result<(i64, Vec<u8>)> {
        let (length, size) = read_varint(cell)
            .and_then(|(length, size)| Some((usize::try_from(length).ok()?, size)))
            .filter(|(length, _)| *length as u64 <= self.size)
            .ok_or_else(|| broken("bad payload length"))?;
        let cell = &cell[size..];
        let (id, size) = read_varint(cell).ok_or_else(|| broken("bad rowid"))?;
        let cell = &cell[size..];
        let (here, rest) = cell
            .split_at_checked(self.length_in_cell(length))
            .ok_or_else(|| broken("payload out of range"))?;
        let mut row = here.to_vec();
        if row.len() == length {
            return Ok((id, row));
        }
        let mut next =
            page_number_at(rest, 0).ok_or_else(|| broken("overflow pointer out of range"))?;
        let mut seen = HashSet::new();
        while row.len() < length {
            if next == 0 || !seen.insert(next) {
                return Err(broken("broken overflow chain"));
            }
            let page = self.page(next)?;
            next = page_number_at(&page, 0).unwrap_or_default();
            let rest = &page[4..];
            row.extend_from_slice(&rest[..rest.len().min(length - row.len())]);
        }
        Ok((id, row))
    }

    /// How much of a row of this length stands in the cell itself.
    fn length_in_cell(&self, length: usize) -> usize {
        let most = self.usable - 35;
        if length <= most {
            return length;
        }
        let least = (self.usable - 12) * 32 / 255 - 23;
        let fitting = least + (length - least) % (self.usable - 4);
        if fitting > most { least } else { fitting }
    }
}

/// The place has to be inside.
fn number_at(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn page_number_at(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u64::from(u32::from_be_bytes(*bytes)))
}

// Changes that are not in the main file yet

/// Whether the log beside the database has changes that are missing in the database. If the log
/// looks unusual, it counts as if it had some, because an old value could be the wrong account.
pub fn log_waits(log: &str, page_size: usize) -> bool {
    let Some(start) = first_bytes::<56>(log) else {
        return false;
    };
    let (header, frame) = start.split_at(32);
    let is_log = matches!(header[..4], [0x37, 0x7f, 0x06, 0x82 | 0x83]);
    // Old entries have another mark than the header.
    !is_log || page_number_at(header, 8) != Some(page_size as u64) || header[16..24] == frame[8..16]
}

/// Whether SQLite would first have to undo a half-finished change.
pub fn journal_waits(journal: &str) -> bool {
    first_bytes::<28>(journal)
        .is_some_and(|start| start.starts_with(&[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]))
}

fn first_bytes<const N: usize>(path: impl AsRef<Path>) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    File::open(path).ok()?.read_exact(&mut bytes).ok()?;
    Some(bytes)
}
