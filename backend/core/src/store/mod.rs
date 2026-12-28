//! The one local database: undo history, what Home knows, how folders were left, and more as stories need it.
//!
//! It holds real paths, because undo needs them, so it never leaves this PC.

mod error;
mod home;
mod organise;
mod photos;
pub mod sync;
#[cfg(test)]
#[path = "../../tests/unit/store.rs"]
pub(crate) mod tests;
mod upgrades;
mod views;

use crate::logs::{Job, events};
use rusqlite::{Connection, Transaction};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub use error::StoreError;
pub use home::{SavedHome, SavedPin};
pub use organise::ToMark;
pub(crate) use organise::{follow, has_marks};
pub use photos::{PhotoDate, PhotoDates};

/// The open database. Keep one per app and use it from one thread at a time.
#[derive(Debug)]
pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the database at `path`, making or upgrading it when needed.
    ///
    /// A damaged file is moved aside and replaced by an empty one. The second value is then its new place, to tell the user.
    pub fn open(path: &Path) -> Result<(Self, Option<PathBuf>), StoreError> {
        let job = Job::start(events::STORE_OPEN);
        let (mut connection, damaged) = match open_or_replace(path) {
            Ok(opened) => opened,
            Err(error) => {
                job.failed(error.code());
                return Err(error);
            }
        };
        job.done(None);
        upgrades::run(&mut connection, upgrades::ALL)?;
        Ok((Self { connection }, damaged))
    }

    /// A database that is lost on exit, for when the real one cannot be opened.
    pub fn in_memory() -> Result<Self, StoreError> {
        let mut connection = Connection::open_in_memory()?;
        upgrades::run(&mut connection, upgrades::ALL)?;
        Ok(Self { connection })
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Runs `work` as one change: all of it is saved, or nothing.
    ///
    /// A killed app loses nothing that was saved. A power cut may lose the last moments.
    pub(crate) fn write<T>(&self, work: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Result<T, StoreError> {
        let transaction = self.connection.unchecked_transaction()?;
        let result = work(&transaction)?;
        transaction.commit()?;
        Ok(result)
    }

    /// Like [`Self::write`], and waits until the disk really has it, so a power cut loses nothing either.
    pub(crate) fn write_to_disk<T>(
        &self,
        work: impl FnOnce(&Transaction) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        self.connection.pragma_update(None, "synchronous", "FULL")?;
        let result = self.write(work);
        // Staying at FULL is only slower, and the work above may be saved already, so this is not an error.
        let _ = self.connection.pragma_update(None, "synchronous", "NORMAL");
        result
    }
}

fn open_or_replace(path: &Path) -> Result<(Connection, Option<PathBuf>), StoreError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    match connect(path) {
        Err(StoreError::Damaged) => {
            let copy = move_aside(path)?;
            Ok((connect(path)?, Some(copy)))
        }
        result => Ok((result?, None)),
    }
}

fn connect(path: &Path) -> Result<Connection, StoreError> {
    let connection = Connection::open(path)?;
    // Write-ahead logging keeps every saved change when the app is killed, without waiting for the disk each time.
    connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    // SQLite quietly opens a file it cannot write. Better to know now than at the first change.
    if connection.is_readonly("main")? {
        return Err(StoreError::AccessDenied);
    }
    let health: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if health == "ok" { Ok(connection) } else { Err(StoreError::Damaged) }
}

/// Renames a damaged database, with its write-ahead file, to the first free `.damaged-N` name.
fn move_aside(path: &Path) -> Result<PathBuf, StoreError> {
    let mut number = 1;
    let copy = loop {
        let copy = with_ending(path, &format!(".damaged-{number}"));
        if !copy.try_exists()? {
            break copy;
        }
        number += 1;
    };
    // The database goes first: SQLite ignores a write-ahead file that has no database, should we be killed in between.
    fs::rename(path, &copy)?;
    let waiting = with_ending(path, "-wal");
    if waiting.try_exists()? {
        fs::rename(waiting, with_ending(&copy, "-wal"))?;
    }
    Ok(copy)
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}
