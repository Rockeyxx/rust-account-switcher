//! Changes a text the way a recipe asks, such as `<token>|jwtClaim(sub)`.

use super::select::token_claim;

/// A text, and the functions that change it one after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pipeline<'a> {
    pub text: &'a str,
    /// Such as `replaceAll(a,b)`, without the quotes of the recipe.
    pub transforms: Vec<String>,
}

impl<'a> Pipeline<'a> {
    /// The text ends at the first `|` with a function behind it.
    pub fn parse(text: &'a str) -> Self {
        let text = text.trim();
        for (bar, _) in text.match_indices('|') {
            let transforms = read_transforms(&text[bar + 1..]);
            if !transforms.is_empty() {
                let text = text[..bar].trim();
                return Self { text, transforms };
            }
        }
        let transforms = Vec::new();
        Self { text, transforms }
    }

    pub fn run(&self) -> String {
        self.transforms
            .iter()
            .fold(self.text.to_owned(), |text, transform| {
                apply_one(&text, transform)
            })
    }
}

/// Does everything that stands behind the text.
pub fn apply(text: &str) -> String {
    Pipeline::parse(text).run()
}

/// All functions at the beginning of the text, with or without `|` in between.
pub fn read_transforms(mut text: &str) -> Vec<String> {
    let mut transforms = Vec::new();
    while let Some(call) = Call::read(text) {
        transforms.push(call.to_text());
        text = call.rest.strip_prefix('|').unwrap_or(call.rest);
    }
    transforms
}

/// A function with its arguments, and the text behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call<'a> {
    pub name: &'a str,
    pub args: Vec<String>,
    pub rest: &'a str,
}

impl<'a> Call<'a> {
    pub fn read(text: &'a str) -> Option<Self> {
        let text = text.trim();
        // TcNo looks at bytes and takes each one for a character.
        let in_name = |b: &u8| char::from(*b).is_alphabetic() || b.is_ascii_digit() || *b == b'_';
        let open = text.bytes().take_while(in_name).count();
        if open == 0 || text.as_bytes().get(open) != Some(&b'(') {
            return None;
        }
        let mut depth = 0;
        let close = text.bytes().skip(open).position(|b| {
            match b {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            depth == 0
        })? + open;
        Some(Self {
            name: &text[..open],
            args: split_args(&text[open + 1..close]),
            rest: text[close + 1..].trim(),
        })
    }

    /// The quotes are gone here. So a comma in a quoted argument separates two arguments when this
    /// is read again, as in TcNo. No recipe has such a comma.
    pub fn to_text(&self) -> String {
        format!("{}({})", self.name, self.args.join(","))
    }
}

/// Splits at commas that are not in quotes, and takes the quotes away.
pub fn split_args(text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let mut args = vec![String::new()];
    let mut quote = None;
    for c in text.chars() {
        match (quote, c) {
            (Some(end), c) if c == end => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, ',') => args.push(String::new()),
            _ => args.last_mut().expect("never empty").push(c),
        }
    }
    args.iter().map(|arg| arg.trim().to_owned()).collect()
}

/// A function that is unknown or has too few arguments changes nothing.
pub fn apply_one(text: &str, transform: &str) -> String {
    let Some(call) = Call::read(transform) else {
        return text.to_owned();
    };
    let args: Vec<_> = call.args.iter().map(|arg| without_quotes(arg)).collect();
    match (call.name.to_ascii_lowercase().as_str(), &args[..]) {
        ("replacefirst", [old, new, ..]) => replace_first(text, old, new),
        ("replacelast", [old, new, ..]) => replace_last(text, old, new),
        ("replaceall", [old, new, ..]) => text.replace(old, new),
        ("substring", [_]) => substring(text, &call.args[0]),
        ("jwtclaim", [claim]) => token_claim(text, claim).unwrap_or_default(),
        _ => text.to_owned(),
    }
}

pub fn without_quotes(text: &str) -> &str {
    let text = text.trim();
    ['"', '\'']
        .into_iter()
        .find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(text)
}

pub fn replace_first(text: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        return text.to_owned();
    }
    text.replacen(old, new, 1)
}

pub fn replace_last(text: &str, old: &str, new: &str) -> String {
    match text.rfind(old) {
        Some(at) if !old.is_empty() => {
            format!("{}{new}{}", &text[..at], &text[at + old.len()..])
        }
        _ => text.to_owned(),
    }
}

/// `2` is everything after the first two bytes, and `1:3` the second and the third byte.
pub fn substring(text: &str, range: &str) -> String {
    let range = range.trim();
    let bytes = text.as_bytes();
    let number = |text: &str| text.trim().parse::<i64>().ok();
    let index = |text: &str| number(text).and_then(|index| usize::try_from(index).ok());
    let part = match range.split_once(':') {
        Some((start, end)) => {
            let start = index(start).unwrap_or(0);
            let end = index(end).unwrap_or(bytes.len()).min(bytes.len());
            bytes.get(start..end)
        }
        None if number(range).is_none() => Some(bytes),
        None => index(range).and_then(|start| bytes.get(start..)),
    };
    String::from_utf8_lossy(part.unwrap_or_default()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_character_becomes_a_replacement_character() {
        assert_eq!(substring("aübc", "2"), "\u{fffd}bc");
        assert_eq!(substring("aübc", ":2"), "a\u{fffd}");
    }
}
