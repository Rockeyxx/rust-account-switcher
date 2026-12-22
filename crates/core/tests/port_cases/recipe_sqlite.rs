use raswitcher_core::error::Error;
use raswitcher_core::recipe::sqlite::{
    Affinity, Literal, Query, Table, Value as SqlValue, journal_waits, log_waits, read, read_row,
    read_varint, split_definitions, split_name,
};
use serde_json::{Value, json};

use super::Answer;
use super::files::{Files, bytes};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortQueryScalar", 3) => {
            let files = Files::new(&args[0])?;
            match read(&files.put_in(text(1)?), text(2)?) {
                Ok(value) => json!([value, ""]),
                Err(error) => json!(["", problem(error)]),
            }
        }
        ("PortParseQuery", 1) => match Query::parse(text(0)?) {
            Ok(query) => {
                let (value, quoted) = match query.value {
                    Literal::Quoted(value) => (value, true),
                    Literal::Number(value) => (value, false),
                };
                json!([
                    query.column,
                    query.table,
                    query.condition,
                    value,
                    quoted,
                    ""
                ])
            }
            Err(error) => json!(["", "", "", "", false, problem(error)]),
        },
        ("PortParseColumns", 1) => {
            let table = Table::parse(1, text(0)?).map(|table| {
                let columns = table.columns.iter();
                let columns = columns.map(|c| format!("{} {}", letter(c.affinity), c.name));
                let id_column = table.id_column.map_or(-1, |index| index as i64);
                json!([columns.collect::<Vec<_>>(), id_column])
            });
            return Some(table.map_err(|error| error.to_string()));
        }
        ("PortSplitDefs", 1) => json!(split_definitions(text(0)?)),
        ("PortSplitIdent", 1) => json!(split_name(text(0)?)),
        ("PortAffinityOf", 1) => json!(letter(Affinity::of(text(0)?))),
        ("PortWalHasFrames", 2) => {
            json!(log_waits(
                text(0)?,
                usize::try_from(args[1].as_i64()?).unwrap_or(0)
            ))
        }
        ("PortJournalIsHot", 1) => json!(journal_waits(text(0)?)),
        ("PortVarint", 1) => match read_varint(&bytes(text(0)?)) {
            Some((number, size)) => json!([number, size, true]),
            None => json!([0, 0, false]),
        },
        ("PortDecodeRecord", 1) => {
            let row = read_row(&bytes(text(0)?)).map(|values| {
                if values.is_empty() {
                    return Value::Null;
                }
                values.iter().map(kind_and_text).collect()
            });
            return Some(row.map_err(|error| error.to_string()));
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn problem(error: Error) -> String {
    match error {
        Error::System { tried, .. } => tried,
        error => {
            let text = error.to_string();
            if text.starts_with("unsupported query") {
                return "unsupported query".into();
            }
            text
        }
    }
}

fn letter(affinity: Affinity) -> &'static str {
    match affinity {
        Affinity::Integer => "I",
        Affinity::Text => "T",
        Affinity::Blob => "B",
        Affinity::Real => "R",
        Affinity::Numeric => "N",
    }
}

fn kind_and_text(value: &SqlValue) -> String {
    let kind = match value {
        SqlValue::Null => "null",
        SqlValue::Integer(_) => "int",
        SqlValue::Real(_) => "real",
        SqlValue::Text(_) => "text",
        SqlValue::Blob(_) => "blob",
    };
    format!("{kind} {}", value.to_text())
}
