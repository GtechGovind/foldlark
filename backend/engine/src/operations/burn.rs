//! Collects files for a disc.

use backend_core::items::ItemPath;
use backend_system::drives::burn_folder;

use super::{transfer::Mode, work::Worker};

impl Worker<'_> {
    pub fn collect_for_disc(&mut self, items: Vec<ItemPath>) {
        let folder = match self.operations.burn_folder.clone().map_or_else(burn_folder, Ok) {
            Ok(folder) => folder,
            Err(error) => return self.refuse(error.code()),
        };
        let (there, new): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|item| item.parent() == Some(folder.as_path()));
        self.summary.done += there.len();
        if !new.is_empty() {
            self.bring_into(Mode::Copy, new, &folder);
        }
    }
}
