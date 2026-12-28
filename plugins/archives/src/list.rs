//! Finds out what is inside, and tests whether all of it can be read.

use std::path::Path;

use backend_core::items::ItemKind;
use plugin_api::archives::{Done, Entry, Part, Password};

use crate::{
    error::{Code, DAMAGED, DISC_ONLY, NEEDS_PASSWORD, stops_all},
    names::{self, Names},
    parts::PART_MISSING,
    reader::{Item, Kind, Reader},
    talk::Talk,
    writer::Shape,
};

const BATCH: usize = 1000;

pub const LINK: Code = "archive_link";
pub const SPECIAL: Code = "archive_special";

/// The safe name of an entry and whether it is a folder. `None` for the archive's own top folder.
///
/// Whoever reads an archive asks this for each entry in order, so everyone gets the same names.
pub fn identify(item: &Item, names: &mut Names) -> Result<Option<(String, ItemKind)>, Code> {
    let name = names::clean(&item.name)?;
    let kind = match item.kind {
        Kind::Folder => ItemKind::Folder,
        Kind::Other => return Err(SPECIAL),
        _ => ItemKind::File,
    };
    if name.is_empty() { Ok(None) } else { names.give(&name, kind).map(|name| Some((name, kind))) }
}

pub fn list(archive: &Path, talk: &Talk) -> Result<Done, Code> {
    let mut reader = Reader::open(archive, None, talk)?;
    let (mut names, mut batch, mut done) = (Names::default(), Vec::new(), Done::default());
    let mut buffer = Vec::new();
    while let Some(mut item) = reader.next_item()? {
        // One packed file, such as `.gz`, does not say how large it becomes. A list without sizes helps nobody.
        if item.size.is_none() && matches!(item.kind, Kind::File) && !item.locked {
            buffer.resize(crate::BUFFER, 0);
            item.size = Some(read_all(&mut reader, &mut buffer, talk)?);
        }
        let entry = |name, kind, problem: Option<Code>| Entry {
            name,
            folder: kind == ItemKind::Folder,
            size: item.size,
            modified: item.modified.map(|(seconds, _)| seconds),
            locked: item.locked,
            problem: problem.map(Into::into),
        };
        batch.push(match identify(&item, &mut names) {
            Ok(None) => continue,
            Ok(Some((name, kind))) => {
                done.files += u64::from(kind == ItemKind::File);
                done.bytes += item.size.unwrap_or(0);
                entry(name, kind, matches!(item.kind, Kind::Link(_)).then_some(LINK))
            }
            Err(code) => entry(item.name.clone(), ItemKind::File, Some(code)),
        });
        if batch.len() == BATCH {
            talk.send(Part::Entries(std::mem::take(&mut batch)))?;
        }
    }
    if reader.is_disc_only(done.files) {
        return Err(DISC_ONLY);
    }
    talk.send(Part::Entries(batch))?;
    done.can_change = Shape::of(&reader).is_some();
    Ok(done)
}

/// Reads every file to its end. Tells about each one that is damaged.
pub fn test(archive: &Path, password: Option<&Password>, talk: &Talk) -> Result<Done, Code> {
    let mut reader = Reader::open(archive, password, talk)?;
    let (mut names, mut done) = (Names::default(), Done::default());
    let mut buffer = vec![0; crate::BUFFER];
    loop {
        let item = match reader.next_item() {
            Ok(Some(item)) => item,
            Ok(None) => break,
            // The files before are known to be fine, and that is worth telling.
            Err(code) if done.files > 0 && is_damage(code) => {
                talk.left_out(&file_name(archive), code)?;
                break;
            }
            Err(code) => return Err(code),
        };
        if item.locked && password.is_none() {
            return Err(NEEDS_PASSWORD);
        }
        if let Err(code) = identify(&item, &mut names) {
            talk.left_out(&item.name, code)?;
        }
        if !matches!(item.kind, Kind::File) {
            continue;
        }
        match read_all(&mut reader, &mut buffer, talk) {
            Ok(bytes) => {
                done.files += 1;
                done.bytes += bytes;
                talk.item_done();
            }
            Err(code) if stops_all(code) || !is_damage(code) => return Err(code),
            Err(code) => talk.left_out(&item.name, code)?,
        }
    }
    if reader.is_disc_only(done.files) { Err(DISC_ONLY) } else { Ok(done) }
}

fn read_all(reader: &mut Reader, buffer: &mut [u8], talk: &Talk) -> Result<u64, Code> {
    let mut bytes = 0;
    loop {
        match reader.read_data(buffer)? {
            0 => return Ok(bytes),
            count => bytes += count as u64,
        }
        talk.tick()?;
    }
}

pub fn is_damage(code: Code) -> bool {
    matches!(code, DAMAGED | PART_MISSING)
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
