//! Finds the items that have a tag or a note on the disk, also after other programs moved them.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use backend_core::{
    navigation::is_remote,
    organise::{Identity, MarkId, Marked},
    store::ToMark,
};
use backend_system::folders::{Known, Whereabouts, find_by_identity, identify};

use crate::operations::drive_is_there;

/// Items that are gone meanwhile are left out. Nobody could find those of a server or an archive again, so they
/// cannot be marked.
pub(crate) fn to_mark(items: Vec<PathBuf>) -> Result<Vec<ToMark>, &'static str> {
    let mut known = Vec::with_capacity(items.len());
    for path in items {
        if is_remote(&path) {
            return Err("on_a_server");
        }
        match identify(&path) {
            Ok(found) => known.push((path, found.kind, found.identity)),
            Err(_) if path.ancestors().skip(1).any(Path::is_file) => return Err("in_archive"),
            Err(_) => {}
        }
    }
    Ok(known)
}

/// Where a marked item is now. `owners` are the numbers of all marked items.
pub(crate) fn locate(one: &Marked, owners: &HashMap<Identity, MarkId>) -> Marked {
    let here = identify(&one.path).ok().filter(|here| here.kind == one.kind);
    let is_it = |here: &Known| here.identity.is_some() && here.identity == one.identity;
    if here.as_ref().is_some_and(is_it) {
        return Marked { is_gone: false, ..one.clone() };
    }
    if here.is_none() && !drive_is_there(&one.path) {
        return one.clone();
    }
    match one.identity.map_or(Whereabouts::Unknown, |identity| find_by_identity(identity, &one.path)) {
        Whereabouts::At(path) => return Marked { path, is_gone: false, ..one.clone() },
        Whereabouts::InRecycleBin => return Marked { is_gone: true, ..one.clone() },
        Whereabouts::Unknown => {}
    }
    match here {
        // Many programs save by writing a new file and giving it the old name. An item that has marks itself is not it.
        Some(Known { identity, .. })
            if identity.is_none_or(|number| owners.get(&number).is_none_or(|owner| *owner == one.id)) =>
        {
            Marked { identity, is_gone: false, ..one.clone() }
        }
        _ => Marked { is_gone: true, ..one.clone() },
    }
}
