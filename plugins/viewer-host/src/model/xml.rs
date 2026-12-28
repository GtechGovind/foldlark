//! Goes through the tags of an XML text. The files that we read have everything they need in tags.

/// The name of each opening tag without its prefix, and what stands behind it.
pub fn tags(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            rest = &rest[rest.find('<')? + 1..];
            if let Some(comment) = rest.strip_prefix("!--") {
                rest = &comment[comment.find("-->")?..];
                continue;
            }
            let end = rest.find('>')?;
            let tag = rest[..end].trim_end_matches('/');
            rest = &rest[end..];
            if tag.starts_with(['/', '?', '!']) {
                continue;
            }
            let (name, values) = tag.split_once(|letter: char| letter.is_ascii_whitespace()).unwrap_or((tag, ""));
            return Some((name.rsplit(':').next().unwrap_or(name), values));
        }
    })
}

/// The value of `name` in what stands behind the name of a tag. A prefix such as `p:` is part of the name.
pub fn value<'a>(values: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = values;
    loop {
        let (known, after) = rest.split_once('=')?;
        let after = after.trim_start();
        let mark = after.chars().next().filter(|mark| matches!(mark, '"' | '\''))?;
        let (value, next) = after[1..].split_once(mark)?;
        if known.trim() == name {
            return Some(value);
        }
        rest = next;
    }
}
