use std::collections::BTreeSet;

use raswitcher_core::accounts::ordered_ids;
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let ("OrderedIDs", [ids, first]) = (function, args) else {
        return None;
    };
    // Go has two kinds of an empty map and of an empty list, and one of them is `null` in JSON.
    let ids: BTreeSet<&str> = match ids {
        Value::Null => BTreeSet::new(),
        ids => ids.as_object()?.keys().map(String::as_str).collect(),
    };
    let first: Vec<&str> = match first {
        Value::Null => Vec::new(),
        first => first
            .as_array()?
            .iter()
            .map(Value::as_str)
            .collect::<Option<_>>()?,
    };
    Some(Ok(json!(ordered_ids(&ids, &first))))
}
