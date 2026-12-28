//! Remembers when each photo was taken, so that the files are read only once.

use std::{collections::HashMap, time::SystemTime};

use rusqlite::params;

use super::{Store, StoreError};
use crate::{
    items::{ItemPath, Taken},
    operations::rows::{read_path, to_bytes, to_nanos},
};

/// What was read from one photo. Another size or date of change means that it is another file by now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhotoDate {
    pub path: ItemPath,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// `None` when the file does not say.
    pub taken: Option<Taken>,
}

/// All that is known, by path.
#[derive(Default)]
pub struct PhotoDates(HashMap<ItemPath, (i64, Option<i64>, Option<Taken>)>);

impl PhotoDates {
    /// What the file said, or `None` when it has to be read. Each photo is asked once, so that the rest is gone.
    pub fn take(&mut self, photo: &PhotoDate) -> Option<Option<Taken>> {
        let (size, modified, taken) = self.0.remove(&photo.path)?;
        (size == photo.size as i64 && modified == photo.modified.map(to_nanos)).then_some(taken)
    }

    /// Those that nobody asked for.
    pub fn rest(self) -> Vec<ItemPath> {
        self.0.into_keys().collect()
    }
}

impl Store {
    pub fn photo_dates(&self) -> Result<PhotoDates, StoreError> {
        let mut read = self.connection().prepare("SELECT path, size, modified, taken FROM photo_dates")?;
        let rows = read.query_map([], |row| Ok((read_path(row, 0)?, (row.get(1)?, row.get(2)?, row.get(3)?))))?;
        Ok(PhotoDates(rows.collect::<Result<_, _>>()?))
    }

    pub fn save_photo_dates(&self, photos: &[PhotoDate]) -> Result<(), StoreError> {
        self.write(|change| {
            let mut save = change.prepare("INSERT OR REPLACE INTO photo_dates VALUES (?1, ?2, ?3, ?4)")?;
            photos.iter().try_for_each(|photo| {
                let modified = photo.modified.map(to_nanos);
                save.execute(params![to_bytes(&photo.path), photo.size as i64, modified, photo.taken]).map(drop)
            })
        })
    }

    /// Forgets photos that are gone.
    pub fn forget_photo_dates(&self, paths: &[ItemPath]) -> Result<(), StoreError> {
        self.write(|change| {
            let mut forget = change.prepare("DELETE FROM photo_dates WHERE path = ?1")?;
            paths.iter().try_for_each(|path| forget.execute([to_bytes(path)]).map(drop))
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/store/photos.rs"]
mod tests;
