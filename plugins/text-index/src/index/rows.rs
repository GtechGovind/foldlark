//! What is kept about folders and files, row by row.

use std::path::{Path, PathBuf};

use backend_core::items::Item;
use rusqlite::{OptionalExtension, Transaction, params};

use super::{State, pack};
use crate::places::seconds;

/// A file to put into the index, as it is on the disk.
pub struct Todo {
    pub folder: i64,
    pub path: PathBuf,
    pub size: u64,
    pub modified: u32,
}

/// What was found inside a file.
pub enum Content {
    Text(String),
    Document(String),
    Large,
    Nothing,
    /// Not now, such as when another program has it open. It is tried again at the next chance.
    Later,
}

pub struct Known {
    pub id: i64,
    /// Size and date are as before.
    pub is_same: bool,
}

pub fn known(change: &Transaction, folder: i64, item: &Item) -> rusqlite::Result<Option<Known>> {
    let is_same = |size: i64, modified: u32| size.unsigned_abs() == item.size && modified == seconds(item.modified);
    change
        .prepare("SELECT id, size, modified FROM files WHERE folder = ?1 AND name = ?2")?
        .query_row(params![folder, item.name], |row| {
            Ok(Known { id: row.get(0)?, is_same: is_same(row.get(1)?, row.get(2)?) })
        })
        .optional()
}

/// The number of a folder, which is added when it is new.
pub fn folder_id(change: &Transaction, path: &Path) -> rusqlite::Result<i64> {
    let path = path.to_str();
    let known =
        change.prepare("SELECT id FROM folders WHERE path = ?1")?.query_row([path], |row| row.get(0)).optional()?;
    known.map_or_else(|| change.prepare("INSERT INTO folders (path) VALUES (?1)")?.insert([path]), Ok)
}

/// The numbers of a folder and all folders below it.
pub fn below(change: &Transaction, folder: &Path) -> rusqlite::Result<Vec<i64>> {
    let Some(path) = folder.to_str().map(|path| path.trim_end_matches('\\')) else { return Ok(Vec::new()) };
    // The sign after a backslash ends the range of everything that starts with the path and a backslash.
    change
        .prepare("SELECT id FROM folders WHERE path = ?1 OR (path >= ?2 AND path < ?3)")?
        .query_map([path, &format!("{path}\\"), &format!("{path}]")], |row| row.get(0))?
        .collect()
}

pub fn remove_folder(change: &Transaction, id: i64) -> rusqlite::Result<()> {
    for table in ["parts WHERE rowid", "texts WHERE id"] {
        let sql = format!("DELETE FROM {table} IN (SELECT id FROM files WHERE folder = ?1)");
        change.prepare(&sql)?.execute([id])?;
    }
    change.prepare("DELETE FROM files WHERE folder = ?1")?.execute([id])?;
    change.prepare("DELETE FROM folders WHERE id = ?1")?.execute([id])?;
    Ok(())
}

pub fn remove_file(change: &Transaction, id: i64) -> rusqlite::Result<()> {
    for sql in
        ["DELETE FROM parts WHERE rowid = ?1", "DELETE FROM texts WHERE id = ?1", "DELETE FROM files WHERE id = ?1"]
    {
        change.prepare(sql)?.execute([id])?;
    }
    Ok(())
}

/// True when one more file can be found by its text.
pub fn write(change: &Transaction, file: &Todo, content: Content) -> rusqlite::Result<bool> {
    let name = file.path.file_name().map(|name| name.to_string_lossy());
    let old: Option<(i64, i64)> = change
        .prepare("SELECT id, state FROM files WHERE folder = ?1 AND name = ?2")?
        .query_row(params![file.folder, name], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let was_there = old.is_some_and(|(_, state)| state != State::Nothing as i64);
    if let Some((id, _)) = old {
        remove_file(change, id)?;
    }
    let (state, text) = match &content {
        Content::Later => return Ok(false),
        Content::Nothing => (State::Nothing, None),
        Content::Large => (State::Large, None),
        Content::Text(text) => (State::Text, Some(text)),
        Content::Document(text) => (State::Document, Some(text)),
    };
    let size = i64::try_from(file.size).unwrap_or(i64::MAX);
    let id = change
        .prepare("INSERT INTO files (folder, name, size, modified, state) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .insert(params![file.folder, name, size, file.modified, state as i64])?;
    if let Some(text) = text {
        change.prepare("INSERT INTO parts (rowid, text) VALUES (?1, ?2)")?.execute(params![id, text])?;
        if state == State::Document {
            let packed = pack::pack(text);
            change.prepare("INSERT INTO texts (id, packed) VALUES (?1, ?2)")?.execute(params![id, packed])?;
        }
    }
    Ok(state != State::Nothing && !was_there)
}
