//! Takes items out of the Recycle Bin, and empties it.

use std::{collections::HashMap, path::Path};

use backend_core::items::ItemPath;
use backend_system::operations::{self as system, OperationError};

use super::{Question, Reply, transfer::Mode, work::Worker};

impl Worker<'_> {
    pub fn restore(&mut self, items: &[ItemPath]) {
        let mut originals = HashMap::new();
        let listed = system::list_recycle_bin(&|| self.talk.stopped(), &mut |batch| {
            originals.extend(batch.into_iter().map(|item| (item.in_bin, item.original)));
        });
        match listed {
            Err(OperationError::Cancelled) => return,
            Err(reason) => return self.refuse(reason.code()),
            Ok(()) => {}
        }
        let mut found = Vec::new();
        for item in items {
            match originals.remove(item) {
                Some(original) => found.push((item.clone(), original)),
                None => self.fail(item, None, OperationError::NotFound.code()),
            }
        }
        self.bring(Mode::Restore, found);
    }

    pub fn empty_bin(&mut self, drive: Option<&Path>) {
        if self.ask(Question::EmptyRecycleBin) != Some(Reply::Yes) {
            return;
        }
        self.summary.problem = system::empty_recycle_bin(drive).err().map(|reason| reason.code());
    }
}
