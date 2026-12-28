//! Writes a copy of an archive in which something is added, removed or called differently.
//!
//! The old archive is only read. The app puts the new one in its place when it is complete.

use std::{collections::HashSet, path::Path};

use backend_core::items::ItemKind;
use plugin_api::archives::{Added, Changes, Done, Level, Password, Source};

use crate::{
    error::{Code, NEEDS_PASSWORD, READ_ONLY, io_code},
    list::identify,
    mark::Mark,
    names::{self, Names},
    pack::Items,
    parts::Output,
    reader::{Kind, Reader},
    talk::Talk,
    writer::{Shape, Writer},
};

/// What the first look at the old archive tells.
struct Old {
    shape: Shape,
    is_locked: bool,
    files: u64,
    bytes: u64,
    /// Folders that would vanish with the last item in them.
    emptied: Vec<Added>,
}

pub fn change(
    archive: &Path,
    to: &Path,
    changes: &Changes,
    password: Option<&Password>,
    talk: &Talk,
) -> Result<Done, Code> {
    let old = look(archive, changes, talk)?;
    if old.is_locked && password.is_none() {
        return Err(NEEDS_PASSWORD);
    }
    let added = Items::find(&[old.emptied, changes.add.clone()].concat(), to, talk)?;
    talk.expect(old.files + added.files(), old.bytes + added.bytes());

    let output = Output::new(to, None)?;
    let mut writer = Writer::new(output, old.shape, Level::Normal, password.filter(|_| old.is_locked), talk)?;
    let mut reader = Reader::open(archive, password, talk)?;
    let mut names = Names::default();
    let mut buffer = vec![0; crate::BUFFER];
    let mut kept = Done { can_change: true, ..Done::default() };
    while let Some(item) = reader.next_item()? {
        talk.tick()?;
        // Entries with a bad name stay as they are. Changing one thing must not lose another.
        let new_name = match identify(&item, &mut names) {
            Ok(Some((name, _))) => match changes.new_name(&name) {
                NewName::Same => None,
                NewName::Gone => continue,
                NewName::Other(name) => Some(name),
            },
            _ => None,
        };
        writer.begin_like(&reader, new_name.as_deref())?;
        if matches!(item.kind, Kind::File) {
            loop {
                let count = reader.read_data(&mut buffer)?;
                if count == 0 {
                    break;
                }
                writer.write_data(&buffer[..count])?;
                kept.bytes += count as u64;
                talk.moved(count as u64);
                talk.tick()?;
            }
            kept.files += 1;
            talk.item_done();
        }
        writer.end_entry()?;
    }
    let new = added.write(&mut writer, talk)?;
    writer.finish()?;
    if let Some(mark) = Mark::of(archive)? {
        mark.put_on(to).map_err(|error| io_code(&error))?;
    }
    Ok(Done { files: kept.files + new.files, bytes: kept.bytes + new.bytes, ..kept })
}

fn look(archive: &Path, changes: &Changes, talk: &Talk) -> Result<Old, Code> {
    let mut reader = Reader::open(archive, None, talk)?;
    let mut names = Names::default();
    let (mut is_locked, mut files, mut bytes) = (false, 0, 0);
    let (mut left, mut emptied) = (HashSet::new(), Vec::new());
    while let Some(item) = reader.next_item()? {
        is_locked |= item.locked;
        if let Kind::SameAs(other) = &item.kind
            && names::clean(other).is_ok_and(|other| !matches!(changes.new_name(&other), NewName::Same))
        {
            // It would then point to nothing.
            return Err(READ_ONLY);
        }
        let Ok(Some((name, kind))) = identify(&item, &mut names) else { continue };
        let folder = names::split(&name).0;
        match changes.new_name(&name) {
            NewName::Gone => {
                if !folder.is_empty() {
                    emptied.push(folder.to_owned());
                }
                continue;
            }
            NewName::Same => {
                left.insert(names::key(folder));
                if kind == ItemKind::Folder {
                    left.insert(names::key(&name));
                }
            }
            NewName::Other(_) => {}
        }
        if kind == ItemKind::File {
            files += 1;
            bytes += item.size.unwrap_or(0);
        }
    }
    // An archive without entries has no kind that could be kept.
    let shape = Shape::of(&reader).ok_or(READ_ONLY)?;
    emptied.sort();
    emptied.dedup();
    emptied.retain(|folder| {
        let is_there = left.iter().any(|name| names::below(name, folder).is_some());
        !is_there && matches!(changes.new_name(folder), NewName::Same)
    });
    let emptied = emptied.into_iter().map(|to| Added { from: Source::EmptyFolder, to }).collect();
    Ok(Old { shape, is_locked, files, bytes, emptied })
}

enum NewName {
    Same,
    Gone,
    Other(String),
}

trait Rename {
    fn new_name(&self, name: &str) -> NewName;
}

impl Rename for Changes {
    fn new_name(&self, name: &str) -> NewName {
        if self.remove.iter().any(|gone| names::below(name, gone).is_some()) {
            return NewName::Gone;
        }
        let renamed = self.rename.iter().find_map(|(from, to)| Some((names::below(name, from)?, to)));
        match renamed {
            None => NewName::Same,
            Some(("", to)) => NewName::Other(to.clone()),
            Some((rest, to)) => NewName::Other(format!("{to}/{rest}")),
        }
    }
}
