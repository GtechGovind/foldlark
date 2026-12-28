//! Looks at many items without a question to a server for each one.

use std::{collections::HashMap, path::Path};

use backend_core::{items::ItemPath, navigation::is_remote, operations::Stamp};
use backend_system::operations::OperationError;

use super::look;
use crate::remote::places;

/// For the first few items in a folder, one question each is quicker than the whole list.
const FEW: u32 = 3;

/// What was on servers a moment ago. Make a new one after anything changed there.
#[derive(Default)]
pub struct Seen {
    folders: HashMap<ItemPath, Folder>,
    /// The server does not answer, so nobody waits for it once more.
    lost: Option<OperationError>,
}

#[derive(Default)]
struct Folder {
    asked: u32,
    items: Option<HashMap<String, Stamp>>,
}

impl Seen {
    /// Like [`look::look`].
    pub fn look(&mut self, path: &Path) -> look::Looked {
        if !is_remote(path) {
            return look::look(path);
        }
        if let Some(reason) = self.lost {
            return Err(reason);
        }
        self.ask(path).inspect_err(|reason| self.lost = places::is_about_server(*reason).then_some(*reason))
    }

    /// Like [`look::look_inside`].
    pub fn look_inside(&mut self, path: &Path) -> look::Looked {
        if is_remote(path) { self.look(path) } else { look::look_inside(path) }
    }

    fn ask(&mut self, path: &Path) -> look::Looked {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|name| name.to_str())) else {
            return look::look(path);
        };
        let known = self.folders.entry(folder.to_owned()).or_default();
        known.asked += 1;
        if known.asked <= FEW {
            return look::look(path);
        }
        if known.items.is_none() {
            let entries = match places::entries(folder) {
                Err(OperationError::NotFound) => Vec::new(),
                other => other?,
            };
            known.items = Some(entries.iter().map(|entry| (entry.name.clone(), places::stamp(entry))).collect());
        }
        Ok(known.items.as_ref().and_then(|items| items.get(name)).copied())
    }
}
