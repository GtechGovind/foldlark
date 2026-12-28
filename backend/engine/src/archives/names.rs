//! Which names are archives, and how paths in them are put together.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use backend_core::{navigation::is_remote, operations::names::check_name};

/// What opens like a folder. Others, such as `.docx`, are archives too, but belong to an app.
const ENDINGS: [&str; 23] = [
    "7z", "bz2", "cab", "gz", "iso", "lha", "lz", "lz4", "lzh", "lzma", "rar", "tar", "taz", "tbz", "tbz2", "tgz",
    "tlz", "txz", "tzst", "xz", "z", "zip", "zst",
];
/// Everything that can go wrong with an archive. The language files have a text for each.
const CODES: [&str; 31] = [
    "access_denied",
    "already_exists",
    "archive_cannot_lock",
    "archive_damaged",
    "archive_device_name",
    "archive_disc_only",
    "archive_link",
    "archive_name_twice",
    "archive_no_library",
    "archive_not_made",
    "archive_other_lock",
    "archive_part_missing",
    "archive_password",
    "archive_read_only",
    "archive_special",
    "archive_too_large",
    "archive_too_many",
    "archive_unknown",
    "archive_unsafe_name",
    "archive_wrong_password",
    "bad_name",
    "cancelled",
    "changed",
    "disk_full",
    "drive_gone",
    "file_too_large",
    "in_use",
    "name_too_long",
    "not_found",
    "path_too_long",
    "read_only_drive",
];

/// Whether the name says that this is an archive that opens here. On a server none does. Looks at nothing on the disk.
pub fn is_archive(path: &Path) -> bool {
    if is_remote(path) {
        return false;
    }
    let is_known = |name: &Path| {
        name.extension().is_some_and(|ending| ENDINGS.iter().any(|known| ending.eq_ignore_ascii_case(known)))
    };
    match path.extension() {
        // The first part stands for all of them.
        Some(ending) if ending == "001" => is_known(Path::new(path.file_stem().unwrap_or_default())),
        _ => is_known(path),
    }
}

/// Whether `path` or a folder above it is called like an archive. Quick enough for the window.
pub fn may_be_inside(path: &Path) -> bool {
    path.ancestors().any(is_archive)
}

/// The name of an archive without its endings, for the folder it is unpacked to.
pub fn stem(archive: &Path) -> String {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    let small = name.to_ascii_lowercase();
    let mut end = small.strip_suffix(".001").unwrap_or(&small).len();
    if let Some(dot) = small[..end].rfind('.').filter(|dot| *dot > 0) {
        end = dot;
    }
    let part = |text: &str| -> Option<usize> {
        let start = text.trim_end_matches(|letter: char| letter.is_ascii_digit());
        (start.len() < text.len()).then(|| start.strip_suffix(".part").map(str::len)).flatten()
    };
    end = small[..end].strip_suffix(".tar").map(str::len).or_else(|| part(&small[..end])).unwrap_or(end);
    // Windows takes away dots and spaces at the end of a folder's name.
    let stem = name[..end].trim_end_matches(['.', ' ']);
    if stem.is_empty() { name.into_owned() } else { stem.to_owned() }
}

/// `inside` below `archive`, as the user sees it.
pub fn join(archive: &Path, inside: &str) -> PathBuf {
    let mut path = OsString::from(archive);
    if !inside.is_empty() {
        // Not `PathBuf::join`: a bad name such as `C:\evil.exe` would take the place of the whole path.
        path.push("\\");
        path.push(inside.replace('/', "\\"));
    }
    path.into()
}

/// Where the first name of an archive ends in `inside`. The last name of all only counts with `last`.
pub fn next_archive(inside: &str, last: bool) -> Option<usize> {
    let ends = inside.match_indices('/').map(|(at, _)| at).filter(|at| *at > 0);
    let whole = (last && !inside.is_empty()).then_some(inside.len());
    ends.chain(whole).find(|end| is_archive(Path::new(&inside[..*end])))
}

/// Whether a part of a path is a name that Windows takes as it is.
pub fn is_clean(name: &str) -> bool {
    check_name(name).is_ok()
}

/// The same code, from our own list. The plugin may send anything.
pub fn known_code(code: &str) -> &'static str {
    CODES.iter().find(|known| **known == code).copied().unwrap_or("failed")
}

#[cfg(test)]
#[path = "../../tests/unit/archives/names.rs"]
mod tests;
