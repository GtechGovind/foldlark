//! The date of an item in words, or in full as Windows writes it.

use std::time::SystemTime;

use backend_core::{items::Item, navigation::Place};
use backend_engine::files::full_date;

use crate::files::{
    FolderView,
    words::{changed, deleted},
};

/// Everything the text of a date depends on.
#[derive(Clone, Copy)]
pub struct Dates {
    /// What the user's clock adds to world time, in seconds.
    offset: i64,
    /// The titles of the groups say the day already.
    has_title: bool,
    pub is_bin: bool,
    is_full: bool,
}

impl Dates {
    pub fn text(&self, item: &Item, now: SystemTime) -> String {
        if self.is_full
            && let Some(full) = item.modified.and_then(full_date)
        {
            return full;
        }
        match self.is_bin {
            true => deleted(item.modified, now, self.offset),
            false => changed(item.modified, now, self.offset, self.has_title),
        }
    }
}

impl FolderView {
    pub(in crate::files) fn dates(&self) -> Dates {
        Dates {
            offset: self.clock_offset,
            has_title: self.has_day_titles(),
            is_bin: self.place == Place::RecycleBin,
            is_full: self.chosen.full_dates,
        }
    }
}
