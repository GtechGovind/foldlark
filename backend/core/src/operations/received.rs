//! Names of files that come from another device. Nothing in such a name can be trusted.

use super::names::{check_name, split_ending};
use crate::items::ItemKind;

/// Leaves room for a number such as " (2)" and for the ending of an unfinished file.
const LONGEST: usize = 200;
/// Longer endings are not real ones.
const LONGEST_ENDING: usize = 20;
/// When nothing of the name can be used.
const NAMELESS: &str = "file";

/// A name that is safe to save under, as close as possible to the one that was sent.
///
/// Only the part behind the last slash counts, so `..\..\start.bat` becomes `start.bat`. Whether the name is
/// still free is for the caller to find out.
pub fn received_name(sent: &str) -> String {
    let last = sent.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|letter| !is_hidden(*letter)).map(allowed).collect();
    let clean = shorten(clean.trim_start().trim_end_matches(['.', ' ']));
    match clean {
        clean if clean.trim_matches(['_', '.', ' ']).is_empty() => NAMELESS.into(),
        // A device such as "con.txt".
        clean if check_name(&clean).is_err() => format!("_{clean}"),
        clean => clean,
    }
}

fn allowed(letter: char) -> char {
    if r#"<>:"|?*"#.contains(letter) { '_' } else { letter }
}

/// Signs nobody can see. Some of them turn the text around, so that `gpj.exe` looks like `exe.jpg`.
fn is_hidden(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// Cuts the start and keeps the ending, because Windows opens a file by it.
fn shorten(name: &str) -> String {
    let (start, ending) = match split_ending(name, ItemKind::File) {
        (_, ending) if length(ending) > LONGEST_ENDING => (name, ""),
        parts => parts,
    };
    let mut start = start.to_owned();
    while length(&start) + length(ending) > LONGEST {
        start.pop();
    }
    // The cut may have left a space at the end.
    format!("{start}{ending}").trim_end_matches(['.', ' ']).to_owned()
}

fn length(name: &str) -> usize {
    name.encode_utf16().count()
}

#[cfg(test)]
#[path = "../../tests/unit/operations/received.rs"]
mod tests;
