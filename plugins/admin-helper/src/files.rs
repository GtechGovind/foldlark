//! Copies, deletes and makes files, always through open items and never through a path.

use std::{
    ffi::OsStr,
    io::{Read, Write},
};

use backend_core::{
    items::ItemKind,
    operations::{
        admin::{Inside, Seen, must_stay},
        names::check_name,
    },
};
use backend_system::folders::{For, Held, Listed};

use crate::{
    Code, Codes, Places, STOPPED, Talk,
    check::{open_same, open_target},
    code,
};

const BUFFER: usize = 1 << 20;
/// Windows allows no deeper paths.
const DEEPEST: usize = 1_000;

/// Makes one empty file or folder.
pub fn new(into: &Seen, name: &str, is_folder: bool, talk: &Talk) -> Result<Codes, Code> {
    check_name(name).map_err(|error| error.code())?;
    let kind = if is_folder { ItemKind::Folder } else { ItemKind::File };
    open_target(into, talk)?.make(name.as_ref(), kind).map_err(code)?;
    Ok(vec![None])
}

/// Deletes for good.
pub fn delete(items: &[Seen], talk: &Talk, places: &Places) -> Result<Codes, Code> {
    let mut open = Vec::with_capacity(items.len());
    for seen in items {
        let item = open_same(seen, For::Removing, talk)?;
        if must_stay(&item.real_path().map_err(code)?, &places.protected) {
            return Err("windows_folder");
        }
        open.push(item);
    }
    let step = |bytes| talk.add(1, bytes);
    Ok(open
        .into_iter()
        .map(|item| if talk.is_stopped() { Some(STOPPED) } else { remove(&item, &step, 0).err() })
        .collect())
}

/// Deletes an item and everything in it. What cannot go stays, with the folders above it.
///
/// `step` gets the size of each item that is gone, and stops the work with an error.
pub fn remove(item: &Held, step: &dyn Fn(u64) -> Result<(), Code>, depth: usize) -> Result<(), Code> {
    let facts = item.facts().map_err(code)?;
    let mut result = if depth > DEEPEST { Err("path_too_long") } else { Ok(()) };
    if facts.is_folder() && !facts.is_link() && result.is_ok() {
        for child in item.list().map_err(code)? {
            let gone =
                item.child(&child.name, For::Removing).map_err(code).and_then(|child| remove(&child, step, depth + 1));
            if gone == Err(STOPPED) {
                return gone;
            }
            // The first reason is told, and the rest still goes.
            result = result.and(gone);
        }
    }
    result?;
    item.delete().map_err(code)?;
    step(facts.size)
}

/// Copies a file to a new name in `into`. Nothing is left of it when that fails.
pub fn copy_file(from: &Held, into: &Held, name: &OsStr, talk: &Talk) -> Result<Held, Code> {
    let new = into.make(name, ItemKind::File).map_err(code)?;
    match fill(from, &new, talk) {
        Ok(()) => Ok(new),
        Err(reason) => {
            // When this fails too, the first reason says more.
            let _ = new.delete();
            Err(reason)
        }
    }
}

fn fill(from: &Held, new: &Held, talk: &Talk) -> Result<(), Code> {
    pour(&mut from.file(), &mut new.file(), talk)?;
    // Such as the mark that a file came from the internet, which warns before it is opened.
    for part in from.parts().map_err(code)? {
        let mut to = new.part(&part, true).map_err(code)?;
        pour(&mut from.part(&part, false).map_err(code)?, &mut to, talk)?;
    }
    new.look_like(from).map_err(code)?;
    talk.add(1, 0)
}

fn pour(from: &mut impl Read, to: &mut impl Write, talk: &Talk) -> Result<(), Code> {
    let mut buffer = vec![0; BUFFER];
    loop {
        let length = from.read(&mut buffer).map_err(code)?;
        if length == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..length]).map_err(code)?;
        talk.add(0, length as u64)?;
    }
}

/// Copies a folder with everything in it to a new name in `into`, and adds up what it copied.
/// Nothing is left of it when that fails.
pub fn copy_folder(from: &Held, into: &Held, name: &OsStr, talk: &Talk) -> Result<(Held, Inside), Code> {
    let new = into.make(name, ItemKind::Folder).map_err(code)?;
    let mut copied = Inside::default();
    match fill_folder(from, &new, &mut copied, talk, 0) {
        Ok(()) => Ok((new, copied)),
        Err(reason) => {
            let _ = remove(&new, &|_| Ok(()), 0);
            Err(reason)
        }
    }
}

fn fill_folder(from: &Held, new: &Held, copied: &mut Inside, talk: &Talk, depth: usize) -> Result<(), Code> {
    if depth > DEEPEST {
        return Err("path_too_long");
    }
    for item in from.list().map_err(code)? {
        let child = from.child(&item.name, if item.is_folder() { For::Reading } else { For::Copying }).map_err(code)?;
        let facts = child.facts().map_err(code)?;
        can_copy(&facts)?;
        copied.items += 1;
        if facts.is_folder() {
            let below = new.make(&item.name, ItemKind::Folder).map_err(code)?;
            fill_folder(&child, &below, copied, talk, depth + 1)?;
        } else {
            copied.bytes += facts.size;
            copied.newest = copied.newest.max(facts.changed);
            copy_file(&child, new, &item.name, talk)?;
        }
    }
    // Last, because each new item changes the date of its folder.
    new.look_like(from).map_err(code)?;
    talk.add(1, 0)
}

/// Links are not copied: they could lead anywhere. Files that are only online would have to be downloaded.
pub fn can_copy(facts: &Listed) -> Result<(), Code> {
    match facts {
        _ if facts.is_online() => Err("cloud_unavailable"),
        _ if facts.is_link() => Err("has_links"),
        _ => Ok(()),
    }
}
