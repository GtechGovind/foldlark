//! Numbered changes to the tables. Never edit one that has shipped: add the next.

use super::StoreError;
use crate::logs::{Job, events};
use rusqlite::Connection;

/// Number 1 is the first line. The database remembers the last number it has.
pub const ALL: &[&str] = &[
    // 1: the undo journal. `backend/core/src/operations/journal.rs` explains the columns.
    "CREATE TABLE operations (
        id INTEGER PRIMARY KEY,
        kind TEXT NOT NULL,
        started INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE steps (
        id INTEGER PRIMARY KEY,
        operation INTEGER NOT NULL REFERENCES operations (id),
        origin INTEGER NOT NULL,
        backward INTEGER NOT NULL,
        state INTEGER NOT NULL,
        kind TEXT NOT NULL,
        source BLOB,
        target BLOB,
        bin BLOB,
        made_folder INTEGER,
        made_size INTEGER,
        made_modified INTEGER
    ) STRICT;
    CREATE INDEX steps_by_operation ON steps (operation, origin);
    CREATE INDEX steps_planned ON steps (id) WHERE state = 0;",
    // 2: what Home knows. Times are seconds since 1970, paths are UTF-16 bytes, and pins keep their order.
    "CREATE TABLE home_uses (
        path BLOB NOT NULL,
        folder INTEGER NOT NULL,
        edited INTEGER NOT NULL,
        time INTEGER NOT NULL,
        from_windows INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX home_uses_by_time ON home_uses (time);
    CREATE TABLE home_apps (id TEXT PRIMARY KEY, name TEXT NOT NULL, used INTEGER) STRICT;
    CREATE TABLE home_pins (path BLOB NOT NULL, folder INTEGER NOT NULL) STRICT;
    CREATE TABLE home_never (kind TEXT NOT NULL, what BLOB NOT NULL) STRICT;",
    // 3: how each folder was left, as JSON. The folder is written in one form, so it is found again.
    "CREATE TABLE folder_views (id INTEGER PRIMARY KEY, folder TEXT NOT NULL UNIQUE, view TEXT NOT NULL) STRICT;",
    // 4: pins in groups. Without a name a pin is in none.
    "ALTER TABLE home_pins ADD COLUMN in_group TEXT;",
    // 5: tags, collections and notes. `place` is the path in the form we compare, `volume` and `number` find the
    // item again under another name, and `gone` marks one that waits to come back.
    "CREATE TABLE lists (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        color INTEGER NOT NULL,
        shape INTEGER NOT NULL,
        words TEXT,
        folder BLOB
    ) STRICT;
    CREATE TABLE marked (
        id INTEGER PRIMARY KEY,
        path BLOB NOT NULL,
        place TEXT NOT NULL,
        folder INTEGER NOT NULL,
        volume BLOB,
        number BLOB,
        gone INTEGER NOT NULL DEFAULT 0,
        note TEXT NOT NULL DEFAULT ''
    ) STRICT;
    CREATE INDEX marked_by_place ON marked (place);
    CREATE TABLE listed (
        list INTEGER NOT NULL REFERENCES lists (id),
        item INTEGER NOT NULL REFERENCES marked (id),
        PRIMARY KEY (list, item)
    ) STRICT, WITHOUT ROWID;",
    // 6: how two folders looked when they were the same. `numbers` tells one drive at a letter from another one.
    "CREATE TABLE syncs (id INTEGER PRIMARY KEY, place TEXT NOT NULL UNIQUE, numbers BLOB NOT NULL) STRICT;
    CREATE TABLE synced (
        pair INTEGER NOT NULL REFERENCES syncs (id),
        path BLOB NOT NULL,
        folder INTEGER NOT NULL,
        left_size INTEGER NOT NULL,
        left_modified INTEGER,
        right_size INTEGER NOT NULL,
        right_modified INTEGER,
        PRIMARY KEY (pair, path)
    ) STRICT, WITHOUT ROWID;",
    // 7: when photos were taken, in seconds on the camera's clock. Size and date of change tell whether it still holds.
    "CREATE TABLE photo_dates (
        path BLOB PRIMARY KEY,
        size INTEGER NOT NULL,
        modified INTEGER,
        taken INTEGER
    ) STRICT, WITHOUT ROWID;",
];

/// Brings the database to the newest version. All missing upgrades are saved together, or none.
pub fn run(connection: &mut Connection, upgrades: &[&str]) -> Result<(), StoreError> {
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let version = version as usize;
    if version == upgrades.len() {
        return Ok(());
    }
    let job = Job::start(events::STORE_UPGRADE);
    match apply(connection, version, upgrades) {
        Ok(count) => {
            job.done(Some(count));
            Ok(())
        }
        Err(error) => {
            job.failed(error.code());
            Err(error)
        }
    }
}

fn apply(connection: &mut Connection, version: usize, upgrades: &[&str]) -> Result<u64, StoreError> {
    let missing = upgrades.get(version..).ok_or(StoreError::TooNew)?;
    let transaction = connection.transaction()?;
    for upgrade in missing {
        transaction.execute_batch(upgrade)?;
    }
    transaction.pragma_update(None, "user_version", upgrades.len() as u32)?;
    transaction.commit()?;
    Ok(missing.len() as u64)
}
