//! The index: which three letters in a row each file holds, in one SQLite file.
//!
//! Three letters find any part of a word in any language, also in those without spaces. The index only says which
//! files may match. They are read again before anyone sees them, so nothing old or wrong is ever shown.

mod build;
mod pack;
mod rows;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind},
    search::Inside,
};
use rusqlite::{Connection, OpenFlags};

pub use build::{Building, build};

/// Changes when an older index cannot be used any more. It is then made anew.
const VERSION: i64 = 1;
/// Letters in one entry of the index.
const PART: usize = 3;
const SCHEMA: &str = "
    CREATE TABLE folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE COLLATE NOCASE);
    CREATE TABLE files (id INTEGER PRIMARY KEY, folder INTEGER NOT NULL, name TEXT NOT NULL COLLATE NOCASE,
        size INTEGER NOT NULL, modified INTEGER NOT NULL, state INTEGER NOT NULL, UNIQUE (folder, name));
    CREATE INDEX large ON files (id) WHERE state = 3;
    CREATE TABLE texts (id INTEGER PRIMARY KEY, packed BLOB NOT NULL);
    CREATE VIRTUAL TABLE parts USING fts5
        (text, content = '', contentless_delete = 1, detail = none, tokenize = 'trigram');
";

/// What the index holds of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No text, or it could not be read. Kept so that it is not tried again before the file changes.
    Nothing = 0,
    Text = 1,
    /// The text itself is kept too, because taking it out of the document again is slow.
    Document = 2,
    /// Text of many megabytes. It is always read itself.
    Large = 3,
}

pub struct Index {
    db: Connection,
}

/// The folder of the index in the data folder of the app.
fn folder(data: &Path) -> PathBuf {
    data.join("text-index")
}

impl Index {
    /// `None` when there is none, or it cannot be used.
    pub fn open_to_read(data: &Path) -> Option<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(folder(data).join("words.db"), flags).ok()?;
        db.busy_timeout(Duration::from_secs(1)).ok()?;
        (version(&db).ok()? == VERSION).then_some(Self { db })
    }

    /// Makes a new one when there is none or it is damaged. It can always be built again.
    pub fn open_to_write(data: &Path) -> rusqlite::Result<Self> {
        let folder = folder(data);
        // An error shows when the file is opened.
        let _ = fs::create_dir_all(&folder);
        Self::open_or_make(&folder).or_else(|_| {
            remove(data);
            Self::open_or_make(&folder)
        })
    }

    fn open_or_make(folder: &Path) -> rusqlite::Result<Self> {
        let mut db = Connection::open(folder.join("words.db"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        match version(&db)? {
            VERSION => {}
            0 => {
                let change = db.transaction()?;
                change.execute_batch(SCHEMA)?;
                change.pragma_update(None, "user_version", VERSION)?;
                change.commit()?;
            }
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        Ok(Self { db })
    }

    /// Gives every file that may hold `inside`, newest first, until `each` returns false.
    /// `None` when the index cannot know, such as for a pattern or two letters.
    pub fn candidates(&self, inside: &Inside, each: &mut dyn FnMut(&Path, Item, Option<String>) -> bool) -> Option<()> {
        let query = query(inside)?;
        let mut files = self
            .db
            .prepare(
                "SELECT files.id, path, name, size, modified, state FROM files JOIN folders ON folders.id = folder
                 WHERE files.id IN (SELECT rowid FROM parts WHERE parts MATCH ?1
                    UNION ALL SELECT id FROM files WHERE state = 3)
                 ORDER BY modified DESC",
            )
            .ok()?;
        let mut rows = files.query([query]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let modified: u32 = row.get(4).ok()?;
            let item = Item {
                name: row.get(2).ok()?,
                kind: ItemKind::File,
                size: row.get::<_, i64>(3).ok()?.unsigned_abs(),
                modified: (modified != 0).then(|| UNIX_EPOCH + Duration::from_secs(modified.into())),
                hidden: false,
                system: false,
                cloud_only: false,
            };
            let text = if row.get::<_, i64>(5).ok()? == State::Document as i64 {
                Some(self.text(row.get(0).ok()?).unwrap_or_default())
            } else {
                None
            };
            if !each(Path::new(&row.get::<_, String>(1).ok()?), item, text) {
                break;
            }
        }
        Some(())
    }

    fn text(&self, id: i64) -> Option<String> {
        let mut texts = self.db.prepare("SELECT packed FROM texts WHERE id = ?1").ok()?;
        pack::unpack(&texts.query_row([id], |row| row.get::<_, Vec<u8>>(0)).ok()?)
    }

    /// How many files can be found by their text.
    pub fn count(&self) -> rusqlite::Result<u64> {
        let sql = "SELECT count(*) FROM files WHERE state != ?1";
        self.db.query_row(sql, [State::Nothing as i64], |row| row.get::<_, i64>(0)).map(i64::unsigned_abs)
    }
}

/// Deletes the index. Only while it is not open.
fn remove(data: &Path) {
    for name in ["words.db", "words.db-wal", "words.db-shm"] {
        // One that stays makes opening it fail again, and that is told.
        let _ = fs::remove_file(folder(data).join(name));
    }
}

fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Every three letters in a row of every word, all of which must be there.
fn query(inside: &Inside) -> Option<String> {
    let Inside::Words(words) = inside else { return None };
    let mut parts = Vec::new();
    for word in words {
        let letters: Vec<char> = word.chars().collect();
        // Quotes are doubled, so nothing typed is taken for a command.
        parts.extend(
            letters.windows(PART).map(|part| format!("\"{}\"", part.iter().collect::<String>().replace('"', "\"\""))),
        );
    }
    parts.sort_unstable();
    parts.dedup();
    (!parts.is_empty()).then(|| parts.join(" AND "))
}

#[cfg(test)]
#[path = "../../tests/unit/index.rs"]
mod tests;
