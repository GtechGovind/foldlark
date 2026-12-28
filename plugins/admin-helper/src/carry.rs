//! Copies and moves. First every item is opened and checked, and only then the first one is touched.

use std::ffi::{OsStr, OsString};

use backend_core::operations::{
    admin::{Carry, Inside, must_stay},
    names::check_name,
};
use backend_system::folders::{For, Held};

use crate::{
    Code, Codes, Places, STOPPED, Talk,
    check::{id_at, open_same, open_target},
    code,
    files::{can_copy, copy_file, copy_folder, remove},
};

/// One checked item. As long as it is open, nobody can put another one in its place.
struct Ready {
    from: Held,
    into: Held,
    name: OsString,
    /// The file that goes away.
    old: Option<Held>,
    /// For a folder that is copied: what must arrive.
    inside: Option<Inside>,
    only_new_name: bool,
}

pub fn copy(items: &[Carry], talk: &Talk, places: &Places) -> Result<Codes, Code> {
    all(items, false, talk, places)
}

/// Within one folder an item only gets a new name. Otherwise it is copied and then deleted, because an item that is
/// only moved would keep the rights of its old folder: a program could then change what now lies in Program Files.
pub fn move_all(items: &[Carry], talk: &Talk, places: &Places) -> Result<Codes, Code> {
    all(items, true, talk, places)
}

fn all(items: &[Carry], moves: bool, talk: &Talk, places: &Places) -> Result<Codes, Code> {
    let ready = items.iter().map(|item| check(item, moves, talk, places)).collect::<Result<Vec<_>, _>>()?;
    let one = |item: Ready| if talk.is_stopped() { Some(STOPPED) } else { carry(&item, moves, talk).err() };
    Ok(ready.into_iter().map(one).collect())
}

fn check(item: &Carry, moves: bool, talk: &Talk, places: &Places) -> Result<Ready, Code> {
    check_name(&item.name).map_err(|error| error.code())?;
    let name = OsString::from(&item.name);
    let into = open_target(&item.into, talk)?;
    let what_for = match (item.from.is_folder, moves) {
        (true, false) => For::Reading,
        (true, true) => For::Removing,
        (false, false) => For::Copying,
        (false, true) => For::Moving,
    };
    let from = open_same(&item.from, what_for, talk)?;
    let (path, target) = (from.real_path().map_err(code)?, into.real_path().map_err(code)?);
    if moves && must_stay(&path, &places.protected) {
        return Err("windows_folder");
    }
    if target.starts_with(&path) {
        return Err("into_itself");
    }

    let only_new_name = moves && path.parent() == Some(target.as_path());
    let mut inside = None;
    if !only_new_name {
        can_copy(&from.facts().map_err(code)?)?;
        if item.from.is_folder {
            let found = from.inside(&|| talk.is_stopped()).map_err(code)?;
            if found.links > 0 {
                return Err("has_links");
            }
            inside = Some(found);
        }
    }

    let there = id_at(&into, &name)?;
    let old = match &item.replaces {
        Some(old) if there != Some(old.id) => return Err("changed"),
        Some(old) if old.id == item.from.id => return Err("into_itself"),
        Some(old) if old.is_folder => return Err("already_exists"),
        Some(old) => {
            let old = open_same(old, For::Removing, talk)?;
            if must_stay(&old.real_path().map_err(code)?, &places.protected) {
                return Err("windows_folder");
            }
            Some(old)
        }
        // Only small and capital letters change.
        None if only_new_name && there == Some(item.from.id) => None,
        None if there.is_some() => return Err("already_exists"),
        None => None,
    };
    Ok(Ready { from, into, name, old, inside, only_new_name })
}

fn carry(item: &Ready, moves: bool, talk: &Talk) -> Result<(), Code> {
    if item.only_new_name {
        let path = item.from.real_path().map_err(code)?;
        take_place(&item.from, path.file_name().unwrap_or_default(), item)?;
        return talk.add(1, 0);
    }
    if let Some(inside) = item.inside {
        let (new, copied) = copy_folder(&item.from, &item.into, &item.name, talk)?;
        if copied != inside {
            // Somebody added or took away files in the meantime.
            let _ = remove(&new, &|_| Ok(()), 0);
            return Err("changed");
        }
    } else {
        // Under its own name only when it is whole.
        let name = other_name(&item.from, "part")?;
        let new = copy_file(&item.from, &item.into, &name, talk)?;
        if let Err(reason) = take_place(&new, &name, item) {
            let _ = new.delete();
            return Err(reason);
        }
    }
    if !moves {
        return Ok(());
    }
    // What was added to the folder after it was copied must not be lost.
    if item.inside.is_some() && item.from.inside(&|| false).ok() != item.inside {
        return Err("kept_both");
    }
    remove(&item.from, &|_| Ok(()), 0).map_err(|_| "kept_both")
}

/// Gives `new`, now called `before`, its name in place of the old file. When that fails, both are as they were.
fn take_place(new: &Held, before: &OsStr, item: &Ready) -> Result<(), Code> {
    let Some(old) = &item.old else { return new.move_to(&item.into, &item.name).map_err(code) };
    old.move_to(&item.into, &other_name(old, "old")?).map_err(code)?;
    let placed = new.move_to(&item.into, &item.name).and_then(|()| {
        // Windows renames a program that runs, but does not delete it.
        old.delete().inspect_err(|_| _ = new.move_to(&item.into, before))
    });
    placed.map_err(|error| {
        let _ = old.move_to(&item.into, &item.name);
        code(error)
    })
}

/// A name nobody else uses, because the number belongs to this file alone.
fn other_name(file: &Held, ending: &str) -> Result<OsString, Code> {
    let [_, number, _] = file.id().map_err(code)?;
    Ok(OsStr::new(&format!("~foldlark-{number:x}.{ending}")).to_owned())
}
