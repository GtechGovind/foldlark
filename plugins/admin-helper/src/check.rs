//! Looks again, on the open item, whether everything is still as it was when the user was asked.

use std::ffi::OsStr;

use backend_core::operations::admin::Seen;
use backend_system::folders::{For, Held};

use crate::{Code, STOPPED, Talk, code};

const CHANGED: Code = "changed";

/// Opens the item that the user was asked about, and no other.
pub fn open_same(seen: &Seen, what_for: For, talk: &Talk) -> Result<Held, Code> {
    let gone = |error| match code(error) {
        "not_found" => CHANGED,
        other => other,
    };
    let item = Held::open(&seen.path, what_for).map_err(gone)?;
    let now = item.seen(seen.inside.is_some(), &|| talk.is_stopped()).map_err(gone)?;
    if talk.is_stopped() {
        return Err(STOPPED);
    }
    // The path may be written in another way now, such as with a short name.
    if (Seen { path: seen.path.clone(), ..now }) == *seen { Ok(item) } else { Err(CHANGED) }
}

/// Opens a folder to put something into.
pub fn open_target(seen: &Seen, talk: &Talk) -> Result<Held, Code> {
    let folder = open_same(seen, For::Adding, talk)?;
    let facts = folder.facts().map_err(code)?;
    if facts.is_folder() && !facts.is_link() { Ok(folder) } else { Err(CHANGED) }
}

/// What has this name in `folder` now, if anything.
pub fn id_at(folder: &Held, name: &OsStr) -> Result<Option<[u64; 3]>, Code> {
    match folder.child(name, For::Looking).and_then(|item| item.id()) {
        Ok(id) => Ok(Some(id)),
        Err(error) => match code(error) {
            "not_found" => Ok(None),
            other => Err(other),
        },
    }
}
