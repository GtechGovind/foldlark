//! Which keys of the registry speak about some files, the most special first.

use std::path::Path;

use backend_system::shell::registry::Key;
use plugin_api::shell::Target;
use windows::{
    Win32::UI::Shell::{ASSOCF_NOTRUNCATE, ASSOCSTR_PROGID, AssocQueryStringW},
    core::{HSTRING, PWSTR},
};

/// The keys below the classes of Windows that count for everything in `target`.
pub fn kinds(target: &Target) -> Vec<String> {
    if target.is_drop {
        let place = if target.folder.parent().is_none() { "Drive" } else { "Directory" };
        return [place, "Folder"].map(String::from).into();
    }
    let Some((first, others)) = target.items.split_first() else { return vec![r"Directory\Background".into()] };
    let mut kinds = kinds_of(first);
    let mut seen = vec![(first.extension(), first.is_dir())];
    for item in others {
        let look = (item.extension(), item.is_dir());
        // Most files of a selection are alike.
        if !seen.contains(&look) {
            seen.push(look);
            let these = kinds_of(item);
            kinds.retain(|kind| these.contains(kind));
        }
    }
    kinds
}

pub fn kinds_of(item: &Path) -> Vec<String> {
    if item.parent().is_none() {
        return ["Drive", "Folder"].map(String::from).into();
    }
    if item.is_dir() {
        return ["Directory", "Folder", "AllFilesystemObjects"].map(String::from).into();
    }
    let mut kinds = Vec::new();
    // A backslash cannot be in a name, so the ending is always one key.
    if let Some(ending) = item.extension().map(|ending| format!(".{}", ending.to_string_lossy().to_lowercase())) {
        kinds.extend(program_of(&ending));
        let general = Key::of_classes().text(&ending, "PerceivedType");
        kinds.push(ending.clone());
        kinds.push(format!(r"SystemFileAssociations\{ending}"));
        kinds.extend(general.map(|kind| format!(r"SystemFileAssociations\{kind}")));
    }
    kinds.extend(["*", "AllFilesystemObjects"].map(String::from));
    kinds
}

/// The class that does one job, such as a preview, for files of these kinds. The most special one counts.
pub fn handler(kinds: &[String], job: &str, classes: &Key) -> Option<String> {
    kinds.iter().find_map(|kind| classes.text(&format!(r"{kind}\shellex\{job}"), ""))
}

/// The key of the program that opens these files, as the user chose it.
fn program_of(ending: &str) -> Option<String> {
    let mut text = [0; 256];
    let mut length = text.len() as u32;
    let buffer = Some(PWSTR(text.as_mut_ptr()));
    // SAFETY: the texts live through the call, and Windows gets the length of `text`.
    let result = unsafe {
        AssocQueryStringW(ASSOCF_NOTRUNCATE, ASSOCSTR_PROGID, &HSTRING::from(ending), None, buffer, &mut length)
    };
    result.is_ok().then(|| String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)]))
}

#[cfg(test)]
#[path = "../tests/unit/kinds.rs"]
mod tests;
