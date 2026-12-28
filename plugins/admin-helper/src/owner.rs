//! Makes the user the owner of a folder, and gives it back. How it was is on the disk before anything changes.

use std::time::SystemTime;

use backend_core::operations::admin::{NotedItem, RightsNote, Seen, belongs_to_windows};
use backend_system::{
    folders::{For, Held},
    security::{belongs_to_installer, given_to, rights, set_rights},
};

use crate::{Code, Codes, Places, STOPPED, Talk, check::open_same, code, notes};

/// More would make a very large note and take minutes.
const MOST: usize = 20_000;
const DEEPEST: usize = 1_000;

/// All or nothing: when one item cannot be changed, the others get back what they had.
pub fn take(seen: &Seen, user: &str, talk: &Talk, places: &Places) -> Result<Codes, Code> {
    let top = open_same(seen, rights_of(seen.is_folder), talk)?;
    let path = top.real_path().map_err(code)?;
    if belongs_to_windows(&path, &places.protected) {
        return Err("windows_folder");
    }
    let mut found = Found { rights: Vec::new(), items: Vec::new(), talk };
    found.look(&top, &mut Vec::new())?;
    let note =
        RightsNote { path, user: user.into(), when: SystemTime::now(), rights: found.rights, items: found.items };
    let number = notes::write(&places.notes, &note).map_err(code)?;

    for (count, item) in note.items.iter().enumerate() {
        let changed = talk.add(1, 0).and_then(|()| change(&top, item, &note, user));
        if let Err(reason) = changed {
            if put_back(&top, &note, count).is_ok() {
                let _ = notes::remove(&places.notes, number);
                return Err(reason);
            }
            // The note stays, so the user can try again to give it back.
            return Ok(vec![Some("rights_left")]);
        }
    }
    Ok(vec![None])
}

/// Only the user who took it can give it back, and everything about it comes from the note.
pub fn give_back(number: u64, user: &str, talk: &Talk, places: &Places) -> Result<Codes, Code> {
    let note = notes::read(&places.notes, number).map_err(code)?;
    if note.user != user {
        return Err("access_denied");
    }
    let top = Held::open(&note.path, For::Rights).map_err(code)?;
    if belongs_to_windows(&top.real_path().map_err(code)?, &places.protected) {
        return Err("windows_folder");
    }
    if note.items.first().map(|item| item.id) != Some(top.id().map_err(code)?) {
        return Err("changed");
    }
    if talk.is_stopped() {
        return Err(STOPPED);
    }
    if put_back(&top, &note, note.items.len()).is_err() {
        return Ok(vec![Some("rights_left")]);
    }
    let _ = notes::remove(&places.notes, number);
    Ok(vec![None])
}

/// Everything in a folder with its rights.
struct Found<'a, 'b> {
    rights: Vec<String>,
    items: Vec<NotedItem>,
    talk: &'a Talk<'b>,
}

impl Found<'_, '_> {
    fn look(&mut self, item: &Held, below: &mut Vec<String>) -> Result<(), Code> {
        self.talk.add(0, 0)?;
        let facts = item.facts().map_err(code)?;
        let text = rights(item).map_err(code)?;
        if belongs_to_installer(&text) {
            return Err("windows_folder");
        }
        if !facts.is_folder() && item.names().map_err(code)? > 1 {
            // It is also in another folder, that nobody was asked about.
            return Err("has_other_names");
        }
        if self.items.len() >= MOST || below.len() > DEEPEST {
            return Err("too_many");
        }
        // Most items have the same rights as the one before.
        let known = self.rights.iter().rposition(|known| *known == text);
        let index = known.unwrap_or(self.rights.len());
        if known.is_none() {
            self.rights.push(text);
        }
        self.items.push(NotedItem { below: below.clone(), id: item.id().map_err(code)?, rights: index });
        if !facts.is_folder() || facts.is_link() {
            return Ok(());
        }
        // Links stay as they are, and so does everything behind them.
        for child in item.list().map_err(code)?.into_iter().filter(|child| !child.is_link()) {
            let held = item.child(&child.name, rights_of(child.is_folder())).map_err(code)?;
            below.push(child.name.into_string().map_err(|_| "bad_name")?);
            self.look(&held, below)?;
            below.pop();
        }
        Ok(())
    }
}

fn rights_of(is_folder: bool) -> For {
    if is_folder { For::FolderRights } else { For::Rights }
}

fn change(top: &Held, item: &NotedItem, note: &RightsNote, user: &str) -> Result<(), Code> {
    let held = open(top, item)?.ok_or("changed")?;
    let held = held.as_ref().unwrap_or(top);
    let before = note.rights.get(item.rights).ok_or("failed")?;
    if rights(held).map_err(code)? != *before {
        return Err("changed");
    }
    let is_folder = held.facts().map_err(code)?.is_folder();
    set_rights(held, &given_to(before, user, is_folder).ok_or("failed")?).map_err(code)
}

/// The first `count` items get back what they had, the deepest first. What is gone or was replaced is left alone.
fn put_back(top: &Held, note: &RightsNote, count: usize) -> Result<(), Code> {
    let mut result = Ok(());
    for item in note.items.iter().take(count).rev() {
        let one = || {
            let Some(held) = open(top, item)? else { return Ok(()) };
            let before = note.rights.get(item.rights).ok_or("failed")?;
            set_rights(held.as_ref().unwrap_or(top), before).map_err(code)
        };
        result = result.and(one());
    }
    result
}

/// The item of a note. `None` when it is not there any more, and `Some(None)` for `top` itself.
fn open(top: &Held, item: &NotedItem) -> Result<Option<Option<Held>>, Code> {
    let mut held: Option<Held> = None;
    for (at, name) in item.below.iter().enumerate() {
        let what_for = if at + 1 == item.below.len() { For::Rights } else { For::Looking };
        held = match held.as_ref().unwrap_or(top).child(name.as_ref(), what_for).map_err(code) {
            Ok(held) => Some(held),
            Err("not_found") => return Ok(None),
            Err(other) => return Err(other),
        };
    }
    let id = held.as_ref().unwrap_or(top).id().map_err(code)?;
    Ok((id == item.id).then_some(held))
}
