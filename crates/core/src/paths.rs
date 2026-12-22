//! Safe file names.

use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory as _};

/// Turns any text into a name that Windows accepts for a file or a folder, without an extension.
///
/// Letters and numbers of all scripts stay. Other characters become underscores, except for a few
/// harmless ones. The result is empty if nothing usable is left.
pub fn windows_file_name(text: &str, max_chars: Option<usize>) -> String {
    let safe: String = text
        .trim()
        .chars()
        .filter(|c| c.general_category() != GeneralCategory::Format)
        .map(|c| if stays_in_file_name(c) { c } else { '_' })
        .collect();
    let name = finish_file_name(&safe);
    match max_chars.and_then(|max| name.char_indices().nth(max)) {
        Some((cut, _)) => finish_file_name(&name[..cut]),
        None => name,
    }
}

/// Whether Windows reserves this name for a device. The name must not have an extension.
pub fn is_reserved_name(stem: &str) -> bool {
    let stem = stem.trim();
    if let Some((device, number)) = stem.split_at_checked(3)
        && number.len() == 1
        && number.as_bytes()[0].is_ascii_digit()
    {
        return ["COM", "LPT"]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(device));
    }
    ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(stem))
}

fn stays_in_file_name(c: char) -> bool {
    matches!(
        c.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Mark | GeneralCategoryGroup::Number
    ) || " _-.(),'&+[]".contains(c)
}

fn finish_file_name(name: &str) -> String {
    let single = single_underscores(name.trim_end_matches([' ', '.']).trim());
    let name = single.trim_matches('.').trim_matches('_');
    if matches!(name, "." | "..") {
        String::new()
    } else if is_reserved_name(name) {
        format!("{name}_")
    } else {
        name.to_owned()
    }
}

/// Merges neighboring underscores and drops spaces next to an underscore.
fn single_underscores(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let after_underscore = result.ends_with('_');
        let dropped = match c {
            '_' => after_underscore,
            ' ' => after_underscore || chars.peek() == Some(&'_'),
            _ => false,
        };
        if !dropped {
            result.push(c);
        }
    }
    result
}
