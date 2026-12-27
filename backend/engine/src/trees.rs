//! Reads everything below a folder, to compare it with another one.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{Stamp, compare::Entry},
};
use backend_system::{folders::long_path, operations::OperationError};

use crate::Cancel;

const TELL_EVERY: Duration = Duration::from_millis(100);
/// Places of Windows in the root of a drive.
pub const NOT_FOR_USERS: [&str; 2] = ["$Recycle.Bin", "System Volume Information"];

/// What is below one folder. All paths begin there.
#[derive(Debug, Default)]
pub struct Tree {
    pub entries: Vec<Entry>,
    /// Links, and what could not be read. Nobody knows what is behind them, so they must not look deleted.
    pub unknown: Vec<ItemPath>,
}

/// Reads all of `top`. `found` hears now and then how many items there are so far.
///
/// `None` when it was cancelled. The error is a reason why `top` itself cannot be read.
pub fn read(
    top: &Path,
    leave_out: &[&str],
    cancel: &Cancel,
    found: &mut dyn FnMut(u64),
) -> Result<Option<Tree>, &'static str> {
    let exact = long_path(top).map_err(|_| OperationError::BadName.code())?;
    let code = |error: io::Error| OperationError::from(error).code();
    if !fs::metadata(&exact).map_err(code)?.is_dir() {
        return Err("not_a_folder");
    }
    let mut tree = Tree::default();
    let mut folders = vec![PathBuf::new()];
    let mut told = Instant::now();
    while let Some(folder) = folders.pop() {
        let is_top = folder.as_os_str().is_empty();
        let entries =
            match long_path(&top.join(&folder)).map_err(|_| "bad_name").and_then(|at| fs::read_dir(at).map_err(code)) {
                Ok(entries) => entries,
                Err(code) if is_top => return Err(code),
                Err(_) => {
                    tree.unknown.push(folder);
                    continue;
                }
            };
        for entry in entries {
            // Without this name nobody knows what is missing, so all of the folder is unknown.
            let Ok(entry) = entry else {
                if is_top {
                    return Err("failed");
                }
                tree.unknown.push(folder.clone());
                break;
            };
            let name = entry.file_name();
            if is_top && NOT_FOR_USERS.iter().chain(leave_out).any(|other| name.eq_ignore_ascii_case(other)) {
                continue;
            }
            let path = folder.join(name);
            match entry.metadata() {
                Ok(data) if data.is_symlink() => tree.unknown.push(path),
                Ok(data) if data.is_dir() => {
                    let stamp = Stamp { kind: ItemKind::Folder, size: 0, modified: data.modified().ok() };
                    tree.entries.push(Entry { path: path.clone(), stamp });
                    folders.push(path);
                }
                Ok(data) => {
                    let stamp = Stamp { kind: ItemKind::File, size: data.len(), modified: data.modified().ok() };
                    tree.entries.push(Entry { path, stamp });
                }
                Err(_) => tree.unknown.push(path),
            }
        }
        if cancel.is_stopped() {
            return Ok(None);
        }
        if told.elapsed() >= TELL_EVERY {
            told = Instant::now();
            found(tree.entries.len() as u64);
        }
    }
    Ok(Some(tree))
}

/// What is in two folders, and how much was left out.
pub type Both = ([Vec<Entry>; 2], u64);

/// Reads both sides, and leaves out on both what is unknown on one. Says how much that was.
pub fn read_both(
    [left, right]: [&Path; 2],
    leave_out: &[&str],
    cancel: &Cancel,
    found: &mut dyn FnMut(u64),
) -> Result<Option<Both>, (usize, &'static str)> {
    let Some(mut one) = read(left, leave_out, cancel, found).map_err(|code| (0, code))? else { return Ok(None) };
    let before = one.entries.len() as u64;
    let mut found = |count| found(before + count);
    let Some(mut other) = read(right, leave_out, cancel, &mut found).map_err(|code| (1, code))? else {
        return Ok(None);
    };
    let unknown: Vec<Vec<String>> = one.unknown.iter().chain(&other.unknown).map(|path| key(path)).collect();
    if !unknown.is_empty() {
        let is_known = |entry: &Entry| {
            let key = key(&entry.path);
            !unknown.iter().any(|top| key.starts_with(top))
        };
        one.entries.retain(is_known);
        other.entries.retain(is_known);
    }
    Ok(Some(([one.entries, other.entries], unknown.len() as u64)))
}

fn key(path: &Path) -> Vec<String> {
    path.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect()
}
