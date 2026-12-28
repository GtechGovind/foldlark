//! How the user left each folder.

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::{navigation::Place, operations::paths::parts, organise::Listed, settings::View};

/// The folders seen last keep their view. Nobody misses the one of a folder from long ago.
const MOST: u32 = 5000;

/// The same for every way to write the path of a folder. `None` for places without a list.
fn key(place: &Place) -> Option<String> {
    match place {
        Place::Folder(folder) => Some(parts(folder).join("\\")),
        // No path is like this, because it has no drive.
        Place::RecycleBin => Some("recycle bin".to_owned()),
        // The id of a list that was removed never comes again.
        Place::List(Listed::Saved(list)) => Some(format!("list {}", list.0)),
        // Nobody asked to keep these words.
        Place::List(Listed::Found(_)) | Place::Home | Place::Settings | Place::Photos | Place::Tool(_) => None,
    }
}

impl Store {
    /// How `place` was left, if the user ever changed its view.
    pub fn view(&self, place: &Place) -> Result<Option<View>, StoreError> {
        let Some(key) = key(place) else { return Ok(None) };
        let mut read = self.connection().prepare("SELECT view FROM folder_views WHERE folder = ?1")?;
        let text: Option<String> = read.query_row([key], |row| row.get(0)).optional()?;
        // A view that a newer version wrote and we cannot read counts as none.
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Remembers how `place` was left, and forgets the oldest ones when there are too many.
    pub fn save_view(&self, place: &Place, view: &View) -> Result<(), StoreError> {
        let Some(key) = key(place) else { return Ok(()) };
        let text = serde_json::to_string(view).map_err(|_| StoreError::Failed)?;
        self.write(|change| {
            // The row gets a new number, so the lowest are the oldest.
            change.execute("INSERT OR REPLACE INTO folder_views (folder, view) VALUES (?1, ?2)", params![key, text])?;
            change.execute(
                "DELETE FROM folder_views WHERE id <= (SELECT id FROM folder_views ORDER BY id DESC LIMIT 1 OFFSET ?1)",
                [MOST],
            )?;
            Ok(())
        })
    }

    pub fn forget_view(&self, place: &Place) -> Result<(), StoreError> {
        let Some(key) = key(place) else { return Ok(()) };
        self.write(|change| change.execute("DELETE FROM folder_views WHERE folder = ?1", [key]).map(drop))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/store/views.rs"]
mod tests;
