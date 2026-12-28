//! Which names Windows accepts, and names that are still free.

use super::{OperationError, Step, paths::fold};
use crate::items::ItemKind;
use std::path::Path;

/// The longest name on a Windows drive, in UTF-16 units.
const MAX_LENGTH: usize = 255;

/// Says why Windows would refuse or silently change `name`. Quick enough to call on every key press.
pub fn check_name(name: &str) -> Result<(), OperationError> {
    if name.is_empty() {
        return Err(OperationError::EmptyName);
    }
    if let Some(bad) = name.chars().find(|letter| *letter < ' ' || r#"<>:"/\|?*"#.contains(*letter)) {
        return Err(OperationError::ForbiddenCharacter(bad));
    }
    if name.ends_with(['.', ' ']) {
        return Err(OperationError::EndsWithDotOrSpace);
    }
    if is_reserved(name) {
        return Err(OperationError::ReservedName);
    }
    if length(name) > MAX_LENGTH {
        return Err(OperationError::NameTooLong);
    }
    Ok(())
}

/// The nearest name Windows accepts, for files that come from another system.
pub fn clean_name(name: &str) -> String {
    let allowed = |letter: char| if check_name(letter.encode_utf8(&mut [0; 4])).is_ok() { letter } else { '_' };
    // Spaces and dots are refused only at the end.
    let name: String =
        name.chars().map(|letter| if " .".contains(letter) { letter } else { allowed(letter) }).collect();
    let name = name.trim_end_matches(['.', ' ']);
    match check_name(name) {
        Ok(()) => name.to_owned(),
        Err(OperationError::NameTooLong) => {
            let (start, ending) = split_ending(name, ItemKind::File);
            let ending = if length(ending) > MAX_LENGTH / 2 { "" } else { ending };
            let mut start = start.to_owned();
            while length(&start) + length(ending) > MAX_LENGTH && start.pop().is_some() {}
            start + ending
        }
        Err(_) => format!("_{name}"),
    }
}

/// The name before [`keep_both_name`] gave it a number: "photo (2).jpg" was "photo.jpg".
pub fn without_number(name: &str) -> String {
    let (start, ending) = split_ending(name, ItemKind::File);
    let number = start.strip_suffix(')').and_then(|start| start.rsplit_once(" ("));
    match number {
        Some((start, number)) if !number.is_empty() && number.bytes().all(|letter| letter.is_ascii_digit()) => {
            format!("{start}{ending}")
        }
        _ => name.to_owned(),
    }
}

/// Whether Windows takes both for one name in a folder.
pub fn is_same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || !(a.is_ascii() || b.is_ascii()) && fold(a) == fold(b)
}

/// The folders in a new folder's name, so that `a\b\c` makes all three.
///
/// Refuses what would lead out of the open folder, such as `..` or a drive.
pub fn nested_names(name: &str) -> Result<Vec<String>, OperationError> {
    let within = name.strip_suffix(['\\', '/']).unwrap_or(name);
    if within.starts_with(['\\', '/']) || within.as_bytes().get(1) == Some(&b':') {
        return Err(OperationError::LeavesFolder);
    }
    let parts = within.split(['\\', '/']).map(str::trim_start);
    parts
        .map(|part| match part {
            "." | ".." => Err(OperationError::LeavesFolder),
            part => check_name(part).map(|()| part.to_owned()),
        })
        .collect()
}

/// Splits a name into the part F2 selects and its ending with the dot. Folders have no ending.
pub fn split_ending(name: &str, kind: ItemKind) -> (&str, &str) {
    match name.rfind('.') {
        // A dot at the start, as in ".gitignore", is part of the name.
        Some(dot) if dot > 0 && kind == ItemKind::File => name.split_at(dot),
        _ => (name, ""),
    }
}

/// The name for an older copy, such as "letter (2026-12-01 10.00).txt". `when` must fit into a name.
pub fn version_name(name: &str, kind: ItemKind, when: &str) -> String {
    with_note(name, kind, when)
}

/// Puts `note` in brackets before the ending. A long name gets shorter for it.
fn with_note(name: &str, kind: ItemKind, note: &str) -> String {
    // An ending longer than half a name is not a real one, and would leave no room for the note.
    let (mut start, ending) = match split_ending(name, kind) {
        (_, ending) if length(ending) > MAX_LENGTH / 2 => (name, ""),
        parts => parts,
    };
    let tail = format!(" ({note}){ending}");
    while length(start) + length(&tail) > MAX_LENGTH && !start.is_empty() {
        let mut letters = start.chars();
        letters.next_back();
        start = letters.as_str();
    }
    format!("{start}{tail}")
}

/// A free name for "keep both", such as "photo (2).jpg". `taken` says whether a name is in use.
pub fn keep_both_name(name: &str, kind: ItemKind, taken: &dyn Fn(&str) -> bool) -> String {
    let mut number: u64 = 2;
    loop {
        let free = with_note(name, kind, &number.to_string());
        if !taken(&free) {
            return free;
        }
        number += 1;
    }
}

/// Checks a new name for `from`. `None` means the name is unchanged and there is nothing to do.
///
/// `taken` is whether the folder already has something called `new_name`. Changing only capital letters is allowed.
pub fn rename_step(from: &Path, new_name: &str, taken: bool) -> Result<Option<Step>, OperationError> {
    let old_name = from.file_name().unwrap_or_default();
    if old_name == new_name {
        return Ok(None);
    }
    check_name(new_name)?;
    let only_letter_case = old_name.to_str().is_some_and(|old| fold(old) == fold(new_name));
    if taken && !only_letter_case {
        return Err(OperationError::NameTaken);
    }
    Ok(Some(Step::Rename { from: from.to_owned(), to: from.with_file_name(new_name) }))
}

/// Device names stay reserved with any ending: "nul.txt" is still the device.
fn is_reserved(name: &str) -> bool {
    let device = fold(name.split('.').next().unwrap_or_default().trim_end());
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&device.as_str()) {
        return true;
    }
    let Some(port) = device.strip_prefix("COM").or_else(|| device.strip_prefix("LPT")) else {
        return false;
    };
    let mut port = port.chars();
    matches!((port.next(), port.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

fn length(name: &str) -> usize {
    name.encode_utf16().count()
}
