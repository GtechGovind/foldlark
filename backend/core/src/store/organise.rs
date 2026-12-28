//! Saves tags, collections, saved searches and notes, and keeps them with their items.

use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Row, Transaction, params};

use super::{Store, StoreError};
use crate::{
    items::{ItemKind, ItemPath},
    operations::{
        Step, parts,
        rows::{read_path, to_bytes},
    },
    organise::{Identity, List, ListId, ListKind, LookFor, MarkId, Marked, Organised, TagLook, place_key},
};

const KINDS: [(ListKind, &str); 3] =
    [(ListKind::Tag, "tag"), (ListKind::Collection, "collection"), (ListKind::Search, "search")];

/// An item to mark: where it is, what it is, and its number if Windows has one for it.
pub type ToMark = (ItemPath, ItemKind, Option<Identity>);

impl Store {
    /// Everything the user added to files.
    pub fn organised(&self) -> Result<Organised, StoreError> {
        let connection = self.connection();
        let mut lists = connection.prepare("SELECT id, kind, name, color, shape, words, folder FROM lists")?;
        let lists = lists.query_map([], read_list)?.collect::<Result<_, _>>()?;
        let mut marked =
            connection.prepare("SELECT id, path, folder, volume, number, gone, note FROM marked ORDER BY id")?;
        let mut marked = marked.query_map([], read_marked)?.collect::<Result<Vec<_>, _>>()?;
        let mut listed = connection.prepare("SELECT list, item FROM listed ORDER BY item")?;
        let mut rows = listed.query([])?;
        while let Some(row) = rows.next()? {
            let item = MarkId(row.get(1)?);
            if let Ok(at) = marked.binary_search_by_key(&item.0, |one| one.id.0) {
                marked[at].lists.push(ListId(row.get(0)?));
            }
        }
        Ok(Organised::new(lists, marked))
    }

    /// Adds a list when its id is [`ListId::NEW`], or changes the one with this id. The name must be checked already.
    /// The id of a list that was removed never comes again, because the history of a tab may still name it.
    pub fn save_list(&self, list: &List) -> Result<ListId, StoreError> {
        let kind = KINDS.iter().find(|(kind, _)| *kind == list.kind).map(|(_, name)| *name);
        let id = (list.id != ListId::NEW).then_some(list.id.0);
        let words = list.search.as_ref().map(|search| &search.words);
        let folder = list.search.as_ref().and_then(|search| search.folder.as_deref()).map(to_bytes);
        self.write(|change| {
            change.execute(
                "INSERT INTO lists (id, kind, name, color, shape, words, folder) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET name = ?3, color = ?4, shape = ?5, words = ?6, folder = ?7",
                params![id, kind, list.name, list.look.color, list.look.shape, words, folder],
            )?;
            Ok(id.map_or_else(|| ListId(change.last_insert_rowid()), ListId))
        })
    }

    /// Removes a list. Its items stay where they are.
    pub fn remove_list(&self, list: ListId) -> Result<(), StoreError> {
        self.write(|change| {
            change.execute("DELETE FROM listed WHERE list = ?1", [list.0])?;
            change.execute("DELETE FROM lists WHERE id = ?1", [list.0])?;
            forget_empty(change)
        })
    }

    /// Puts all `items` in a list, or takes them out.
    pub fn mark(&self, items: &[ToMark], list: ListId, on: bool) -> Result<(), StoreError> {
        self.write(|change| {
            for item in items {
                if on {
                    let id = find(change, &item.0)?.map_or_else(|| add(change, item), Ok)?;
                    change.execute("INSERT OR IGNORE INTO listed (list, item) VALUES (?1, ?2)", [list.0, id])?;
                } else {
                    change.execute(
                        "DELETE FROM listed WHERE list = ?1
                         AND item IN (SELECT id FROM marked WHERE gone = 0 AND place = ?2)",
                        params![list.0, place_key(&item.0)],
                    )?;
                }
            }
            forget_empty(change)
        })
    }

    /// Gives `to` the lists and the note of the item at `from`, which keeps its own.
    pub fn copy_marks(&self, from: &Path, to: &ToMark) -> Result<(), StoreError> {
        self.write(|change| {
            let Some(old) = find(change, from)? else { return Ok(()) };
            let new = add(change, to)?;
            change.execute(
                "UPDATE marked SET note = (SELECT note FROM marked WHERE id = ?1) WHERE id = ?2",
                [old, new],
            )?;
            change
                .execute("INSERT INTO listed (list, item) SELECT list, ?2 FROM listed WHERE item = ?1", [old, new])?;
            Ok(())
        })
    }

    /// Saves the note of one item. An empty one removes it.
    pub fn save_note(&self, item: &ToMark, note: &str) -> Result<(), StoreError> {
        self.write(|change| {
            let id = match find(change, &item.0)? {
                Some(id) => id,
                None if note.is_empty() => return Ok(()),
                None => add(change, item)?,
            };
            change.execute("UPDATE marked SET note = ?2 WHERE id = ?1", params![id, note])?;
            forget_empty(change)
        })
    }

    /// Saves where marked items are now, after looking for them on the disk. All of them at once, because two may
    /// have swapped their names. An item that moved since `before` was read is left alone: that place is newer.
    pub fn found_marked(&self, found: &[(Marked, Marked)]) -> Result<(), StoreError> {
        self.write(|change| {
            let mut save = change.prepare(
                "UPDATE marked SET path = ?2, place = ?3, volume = ?4, number = ?5, gone = ?6
                 WHERE id = ?1 AND path = ?7",
            )?;
            for (before, now) in found {
                let (volume, number) = identity_columns(now.identity);
                save.execute(params![
                    now.id.0,
                    to_bytes(&now.path),
                    place_key(&now.path),
                    volume,
                    number,
                    now.is_gone,
                    to_bytes(&before.path)
                ])?;
            }
            Ok(())
        })
    }
}

/// Whether anything has a tag, a note or a collection.
pub(crate) fn has_marks(change: &Transaction) -> rusqlite::Result<bool> {
    change.query_row("SELECT EXISTS (SELECT 1 FROM marked)", [], |row| row.get(0))
}

/// Keeps marks with their items after a finished step of our own.
pub(crate) fn follow(change: &Transaction, step: &Step) -> rusqlite::Result<()> {
    match step {
        Step::Move { from, to, .. } | Step::Rename { from, to } => {
            // What had the name before was replaced, so its marks wait like those of anything deleted.
            if place_key(from) != place_key(to) {
                set_gone(change, to, true)?;
            }
            carry(change, from, to)
        }
        Step::Recycle { path } | Step::Delete { path } => set_gone(change, path, true),
        Step::Restore { to, .. } => set_gone(change, to, false),
        Step::Copy { .. } | Step::New { .. } | Step::Link { .. } | Step::Unpack { .. } | Step::Edit { .. } => Ok(()),
    }
}

/// The item itself and everything below it. The letter after `\` ends the names that start with the folder.
const AT_OR_BELOW: &str = "(place = ?1 OR (place > ?1 || '\\' AND place < ?1 || ']'))";

fn set_gone(change: &Transaction, path: &Path, is_gone: bool) -> rusqlite::Result<()> {
    let sql = format!("UPDATE marked SET gone = ?2 WHERE {AT_OR_BELOW}");
    change.execute(&sql, params![place_key(path), is_gone]).map(drop)
}

fn carry(change: &Transaction, from: &Path, to: &Path) -> rusqlite::Result<()> {
    let mut read = change.prepare(&format!("SELECT id, path FROM marked WHERE gone = 0 AND {AT_OR_BELOW}"))?;
    let rows = read.query_map([place_key(from)], |row| Ok((row.get::<_, i64>(0)?, read_path(row, 1)?)))?;
    let depth = parts(from).len();
    for row in rows.collect::<Result<Vec<_>, _>>()? {
        let (id, old) = row;
        // The drive and its root are one part of ours and two of `components`.
        let inside: PathBuf = old.components().skip(depth + 1).collect();
        let new = if inside.as_os_str().is_empty() { to.to_owned() } else { to.join(inside) };
        change.execute(
            "UPDATE marked SET path = ?2, place = ?3 WHERE id = ?1",
            params![id, to_bytes(&new), place_key(&new)],
        )?;
    }
    Ok(())
}

/// The row of the item at this place.
fn find(change: &Transaction, path: &Path) -> rusqlite::Result<Option<i64>> {
    change
        .query_row(
            "SELECT id FROM marked WHERE gone = 0 AND place = ?1 ORDER BY id LIMIT 1",
            [place_key(path)],
            |row| row.get(0),
        )
        .optional()
}

fn add(change: &Transaction, (path, kind, identity): &ToMark) -> rusqlite::Result<i64> {
    let (volume, number) = identity_columns(*identity);
    change.execute(
        "INSERT INTO marked (path, place, folder, volume, number) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![to_bytes(path), place_key(path), *kind == ItemKind::Folder, volume, number],
    )?;
    Ok(change.last_insert_rowid())
}

/// An item without a list and a note is not worth a row.
fn forget_empty(change: &Transaction) -> rusqlite::Result<()> {
    change
        .execute("DELETE FROM marked WHERE note = '' AND NOT EXISTS (SELECT 1 FROM listed WHERE item = marked.id)", [])
        .map(drop)
}

fn identity_columns(identity: Option<Identity>) -> (Option<[u8; 8]>, Option<[u8; 16]>) {
    (identity.map(|it| it.volume.to_le_bytes()), identity.map(|it| it.number))
}

fn read_list(row: &Row) -> rusqlite::Result<List> {
    let name: String = row.get(1)?;
    let kind = KINDS.iter().find(|(_, known)| *known == name).ok_or(rusqlite::Error::InvalidQuery)?.0;
    let folder = if row.get_ref(6)? == rusqlite::types::ValueRef::Null { None } else { Some(read_path(row, 6)?) };
    Ok(List {
        id: ListId(row.get(0)?),
        kind,
        name: row.get(2)?,
        look: TagLook { color: row.get(3)?, shape: row.get(4)? },
        search: row.get::<_, Option<String>>(5)?.map(|words| LookFor { words, folder }),
    })
}

fn read_marked(row: &Row) -> rusqlite::Result<Marked> {
    let (volume, number): (Option<[u8; 8]>, Option<[u8; 16]>) = (row.get(3)?, row.get(4)?);
    Ok(Marked {
        id: MarkId(row.get(0)?),
        path: read_path(row, 1)?,
        kind: if row.get(2)? { ItemKind::Folder } else { ItemKind::File },
        identity: volume.zip(number).map(|(volume, number)| Identity { volume: u64::from_le_bytes(volume), number }),
        is_gone: row.get(5)?,
        note: row.get(6)?,
        lists: Vec::new(),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/store/organise.rs"]
mod tests;
