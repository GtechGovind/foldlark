//! The text of the search box: read into its parts, and changed by the chips.
//!
//! The chips keep nothing of their own. Pressing one changes the text, and the text says which ones are on,
//! so both are always the same search.

/// Everything after one of these is looked for inside files.
pub(super) const TEXT: &str = "text:";
pub(super) const PATTERN: &str = "pattern:";

/// What was typed, cut at spaces. `artist:"pink floyd"` is one part.
pub(super) struct Parts<'a> {
    pub parts: Vec<&'a str>,
    /// The mark, and all that follows it.
    pub inside: Option<(&'static str, &'a str)>,
}

pub(super) fn split(typed: &str) -> Parts<'_> {
    let mut parts = Vec::new();
    let mut rest = typed.trim_start();
    while !rest.is_empty() {
        for mark in [TEXT, PATTERN] {
            if rest.get(..mark.len()).is_some_and(|start| start.eq_ignore_ascii_case(mark)) {
                return Parts { parts, inside: Some((mark, rest[mark.len()..].trim())) };
            }
        }
        let space = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let end = match rest.find(":\"").filter(|quote| *quote < space) {
            // An open quote reaches to the end.
            Some(quote) => rest[quote + 2..].find('"').map_or(rest.len(), |length| quote + 2 + length + 1),
            None => space,
        };
        parts.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    Parts { parts, inside: None }
}

/// The key in small letters and the value of `key:value`, without quotes. Two keys have a second name.
pub(super) fn key_and_value(part: &str) -> Option<(String, &str)> {
    let (key, value) = part.split_once(':')?;
    let key = match key.to_ascii_lowercase() {
        key if key == "kind" => "type".into(),
        key if key == "date" => "changed".into(),
        key => key,
    };
    Some((key, value.trim_matches('"')))
}

/// The value of `key` in `typed`.
pub fn filter_value(typed: &str, key: &str) -> Option<String> {
    let mut values = split(typed).parts.into_iter().filter_map(key_and_value);
    values.rfind(|(own, _)| own == key).map(|(_, value)| value.to_ascii_lowercase())
}

/// `typed` with `key` set to `value`, or without it.
pub fn with_filter(typed: &str, key: &str, value: Option<&str>) -> String {
    let Parts { parts, inside } = split(typed);
    let others = parts.into_iter().filter(|part| key_and_value(part).is_none_or(|(own, _)| own != key));
    let new = value.map(|value| format!("{key}:{value}"));
    let mut all: Vec<String> = others.map(String::from).collect();
    // What is still to be typed goes last, right before the cursor.
    let at = if value.is_some_and(str::is_empty) { all.len() } else { 0 };
    all.splice(at..at, new);
    all.extend(inside.map(|(mark, text)| format!("{mark}{text}")));
    // Room for the next word.
    if all.len() == 1 && value.is_some_and(|value| !value.is_empty()) {
        all.push(String::new());
    }
    all.join(" ")
}

/// Looks for the typed words inside files, or in names again.
pub fn with_inside(typed: &str, is_on: bool) -> String {
    let Parts { parts, inside } = split(typed);
    match (inside, is_on) {
        (Some((_, text)), false) => {
            let words = parts.into_iter().chain((!text.is_empty()).then_some(text));
            words.collect::<Vec<_>>().join(" ")
        }
        (None, true) => {
            let (mut filters, words): (Vec<&str>, Vec<&str>) =
                parts.into_iter().partition(|part| key_and_value(part).is_some());
            let text = format!("{TEXT}{}", words.join(" "));
            filters.push(&text);
            filters.join(" ")
        }
        _ => typed.into(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/search/typed.rs"]
mod tests;
