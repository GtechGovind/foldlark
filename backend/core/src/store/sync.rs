//! Remembers how two folders looked when they were the same, so that a deleted file is not taken for a new one.

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::{
    items::{ItemKind, ItemPath},
    operations::{
        Stamp, path_parts,
        rows::{from_nanos, read_path, to_bytes, to_nanos},
        sync::Known,
    },
    organise::Identity,
};

/// Two folders. The number tells whether it is still the same drive and folder at this place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub left: (ItemPath, Option<Identity>),
    pub right: (ItemPath, Option<Identity>),
}

impl Folders {
    /// Paths that Windows may treat as the same give the same text.
    fn place(&self) -> String {
        [&self.left.0, &self.right.0].map(|path| path_parts(path).join("\\")).join("|")
    }

    fn numbers(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for identity in [self.left.1, self.right.1] {
            bytes.push(u8::from(identity.is_some()));
            if let Some(identity) = identity {
                bytes.extend(identity.volume.to_le_bytes());
                bytes.extend(identity.number);
            }
        }
        bytes
    }
}

impl Store {
    /// What was the same after the last run. Empty when another drive is there now.
    pub fn synced(&self, folders: &Folders) -> Result<Vec<Known>, StoreError> {
        let connection = self.connection();
        let pair: Option<i64> = connection
            .query_row(
                "SELECT id FROM syncs WHERE place = ?1 AND numbers = ?2",
                params![folders.place(), folders.numbers()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(pair) = pair else { return Ok(Vec::new()) };
        let mut known = connection.prepare(
            "SELECT path, folder, left_size, left_modified, right_size, right_modified FROM synced WHERE pair = ?1",
        )?;
        let known = known.query_map([pair], |row| {
            let kind = if row.get(1)? { ItemKind::Folder } else { ItemKind::File };
            let stamp = |first: usize| -> rusqlite::Result<Stamp> {
                let size: i64 = row.get(first)?;
                let modified = row.get::<_, Option<i64>>(first + 1)?.map(from_nanos);
                Ok(Stamp { kind, size: size.unsigned_abs(), modified })
            };
            Ok(Known { path: read_path(row, 0)?, left: stamp(2)?, right: stamp(4)? })
        })?;
        Ok(known.collect::<Result<_, _>>()?)
    }

    /// Replaces what was known about these folders.
    pub fn save_synced(&self, folders: &Folders, known: &[Known]) -> Result<(), StoreError> {
        self.write(|change| {
            let place = folders.place();
            change.execute("DELETE FROM synced WHERE pair IN (SELECT id FROM syncs WHERE place = ?1)", [&place])?;
            change.execute("DELETE FROM syncs WHERE place = ?1", [&place])?;
            change.execute("INSERT INTO syncs (place, numbers) VALUES (?1, ?2)", params![place, folders.numbers()])?;
            let pair = change.last_insert_rowid();
            let mut add = change.prepare(
                "INSERT INTO synced (pair, path, folder, left_size, left_modified, right_size, right_modified)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for one in known {
                add.execute(params![
                    pair,
                    to_bytes(&one.path),
                    one.left.kind == ItemKind::Folder,
                    one.left.size as i64,
                    one.left.modified.map(to_nanos),
                    one.right.size as i64,
                    one.right.modified.map(to_nanos),
                ])?;
            }
            Ok(())
        })
    }

    /// Without this memory nothing is ever deleted two ways. After Undo it would be wrong for some files.
    pub fn forget_synced(&self) -> Result<(), StoreError> {
        self.write(|change| {
            change.execute("DELETE FROM synced", [])?;
            change.execute("DELETE FROM syncs", [])?;
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/store/sync.rs"]
mod tests;
