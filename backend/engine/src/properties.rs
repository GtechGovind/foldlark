//! What is known about chosen files, for the properties window. Quick facts come first.
//!
//! Changes go through [`crate::operations::Task::Edit`], so they can be undone.

use std::{
    fs, io,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::edits::{Field, ON},
};
use backend_system::{
    drives::{disk_report, volume},
    folders::{about, long_path, streams},
    media::read_details,
    operations::read_field,
};

pub use backend_system::{
    drives::{Condition, DiskReport, Volume},
    folders::{About, LinkKind},
    security::Origin,
};

use crate::{Cancel, Events, Running};

/// While a large folder is counted, the numbers so far are sent this often.
const SHOW_EVERY: Duration = Duration::from_millis(200);

/// Facts about files and folders.
#[derive(Clone, Copy)]
pub struct Properties;

/// One value for all chosen items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// All have this one, or all have none.
    Same(Option<String>),
    Different,
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Same(text) => text.as_deref(),
            Self::Different => None,
        }
    }

    fn add(&mut self, field: &Field, next: Option<&str>) {
        if let Self::Same(first) = self
            && !field.is_same(first.as_deref(), next)
        {
            *self = Self::Different;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The one item, when there is only one.
    pub about: Option<About>,
    pub files: usize,
    pub folders: usize,
    /// The one item is a whole drive.
    pub is_drive: bool,
    /// Data beside its content that lists do not show, by name. Only for one item.
    pub streams: Vec<String>,
    /// Where it was downloaded from. Only for one item.
    pub origin: Option<Origin>,
    /// What can be changed, with its value now.
    pub fields: Vec<(Field, Value)>,
}

/// A detail inside the files, such as the artist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// Windows' own name for it.
    pub name: &'static str,
    pub value: Value,
    /// As Windows writes it for people. Empty when the files differ.
    pub shown: String,
    pub can_change: bool,
}

/// How much is in the chosen items, with everything inside folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub is_done: bool,
    /// Some folders cannot be read, so there may be more.
    pub is_part: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// Always first, unless it failed.
    Facts(Box<Facts>),
    Details(Vec<Detail>),
    /// Never for a whole drive, because counting it takes long. Its space is in `Drive`.
    Contents(Contents),
    /// What a drive holds. Only for a whole drive that can be read.
    Drive(Volume),
    /// How well the disk of a whole drive is. `None` when it is not a disk of this PC. Always the last event then.
    Disk(Option<DiskReport>),
    /// Always the last event.
    Failed(&'static str),
}

impl Properties {
    /// Reads everything about `items`, with the details that have these names. Dropping the job ends it.
    pub fn open(&self, items: Vec<ItemPath>, details: &'static [&'static str]) -> io::Result<Running<Event>> {
        let job = Job::start(events::PROPERTIES_OPEN);
        Running::start("properties", move |events, cancel| {
            let drive = whole_drive(&items);
            let facts = match read_facts(&items, cancel) {
                Ok(facts) => Facts { is_drive: drive.is_some(), ..facts },
                // A drive that cannot be read any more is the one whose health matters most.
                Err(code) if drive.is_some() && code != "cancelled" => {
                    Facts { is_drive: true, folders: 1, ..Facts::default() }
                }
                Err(code) => {
                    job.failed(code);
                    events.send(Event::Failed(code));
                    return;
                }
            };
            let has_folders = facts.folders > 0;
            job.done(Some(items.len() as u64));
            if !events.send(Event::Facts(Box::new(facts))) {
                return;
            }
            if let Some(drive) = drive {
                events.send(Event::Details(Vec::new()));
                if let Ok(volume) = volume(drive) {
                    events.send(Event::Drive(volume));
                }
                if !cancel.is_stopped() {
                    events.send(Event::Disk(disk_report(drive)));
                }
                return;
            }
            // Counting folders can take minutes, and the details of files only moments.
            let read = if has_folders { Vec::new() } else { details_of(&items, details, cancel) };
            if !cancel.is_stopped() {
                events.send(Event::Details(read));
                count(&items, events, cancel);
            }
        })
    }
}

/// The one item, when it is a drive with a letter.
fn whole_drive(items: &[ItemPath]) -> Option<&ItemPath> {
    let [item] = items else { return None };
    matches!(item.as_os_str().as_encoded_bytes(), [letter, b':', b'\\'] if letter.is_ascii_alphabetic()).then_some(item)
}

fn read_facts(items: &[ItemPath], cancel: &Cancel) -> Result<Facts, &'static str> {
    let mut facts = Facts::default();
    let mut only = None;
    for path in items {
        if cancel.is_stopped() {
            return Err("cancelled");
        }
        let about = about(path).map_err(|error| error.code())?;
        let on = |is_on: bool| is_on.then_some(ON);
        let mut marks = vec![
            (Field::Hidden, on(about.is_hidden)),
            (Field::Compressed, on(about.is_compressed)),
            (Field::Encrypted, on(about.is_encrypted)),
        ];
        if about.is_folder {
            facts.folders += 1;
        } else {
            facts.files += 1;
            marks.push((Field::ReadOnly, on(about.is_read_only)));
        }
        for (field, value) in marks {
            match facts.fields.iter_mut().find(|(known, _)| *known == field) {
                Some((_, known)) => known.add(&field, value),
                None => facts.fields.push((field, Value::Same(value.map(str::to_owned)))),
            }
        }
        only = Some(about);
    }
    if let [path] = items {
        facts.fields.extend(special(path, facts.folders == 1));
        facts.about = only;
        facts.origin = backend_system::security::origin(path).unwrap_or_default();
        // The mark of a download is told in words of its own.
        let streams = streams(path).unwrap_or_default().into_iter().map(|stream| stream.name);
        facts.streams = streams.filter(|name| name != "Zone.Identifier").collect();
    }
    // The mark of a download counts for all files at once.
    if facts.folders == 0 && facts.files > 0 {
        let mut mark = None;
        for path in items.iter().take_while(|_| !cancel.is_stopped()) {
            // What cannot be read cannot be unblocked either.
            let next = read_field(path, &Field::Origin).unwrap_or_default();
            match &mut mark {
                None => mark = Some(Value::Same(next)),
                Some(mark) => mark.add(&Field::Origin, next.as_deref()),
            }
        }
        facts.fields.extend(mark.map(|mark| (Field::Origin, mark)));
    }
    Ok(facts)
}

/// What only shortcuts, libraries and folders have.
fn special(path: &ItemPath, is_folder: bool) -> Vec<(Field, Value)> {
    let is = |wanted: &str| path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case(wanted));
    let fields = match () {
        () if is_folder => vec![Field::FolderIcon],
        () if is("lnk") => {
            vec![Field::ShortcutTarget, Field::ShortcutArguments, Field::ShortcutFolder, Field::ShortcutComment]
        }
        () if is("library-ms") => vec![Field::LibraryFolders],
        () => Vec::new(),
    };
    // What cannot be read is not offered. A broken shortcut still has its other parts.
    fields
        .into_iter()
        .filter_map(|field| Some((read_field(path, &field).ok()?, field)))
        .map(|(value, field)| (field, Value::Same(value)))
        .collect()
}

fn details_of(items: &[ItemPath], names: &'static [&'static str], cancel: &Cancel) -> Vec<Detail> {
    let mut all: Option<Vec<Detail>> = None;
    for path in items {
        if cancel.is_stopped() {
            return Vec::new();
        }
        // A file that is in use, or only in the cloud, has nothing to show now.
        let read = read_details(path, names).unwrap_or_default();
        let find = |name: &str| read.iter().find(|detail| detail.name == name);
        match &mut all {
            None => {
                let first = names.iter().filter_map(|name| {
                    let detail = find(name)?;
                    Some(Detail {
                        name,
                        value: Value::Same(detail.value.clone()),
                        shown: detail.shown.clone(),
                        can_change: detail.can_change,
                    })
                });
                all = Some(first.collect());
            }
            Some(all) => {
                for detail in &mut *all {
                    let next = find(detail.name);
                    detail.can_change &= next.is_some_and(|next| next.can_change);
                    detail.value.add(&Field::Detail(String::new()), next.and_then(|next| next.value.as_deref()));
                    if detail.value == Value::Different {
                        detail.shown.clear();
                    }
                }
                // Nothing in common, so the rest cannot add anything.
                if all.iter().all(|detail| detail.value == Value::Different && !detail.can_change) {
                    break;
                }
            }
        }
    }
    let mut all = all.unwrap_or_default();
    all.retain(|detail| detail.can_change || detail.value.text().is_some());
    all
}

/// Adds up what is inside. Links are counted as they are, not followed, and nothing is downloaded.
fn count(items: &[ItemPath], events: &Events<Event>, cancel: &Cancel) {
    let mut all = Contents::default();
    let mut waiting: Vec<ItemPath> = Vec::new();
    let mut shown = Instant::now();
    for path in items {
        match long_path(path).ok().and_then(|path| Some((path.symlink_metadata().ok()?, path))) {
            Some((data, path)) => add(&mut all, &data, path, &mut waiting),
            None => all.is_part = true,
        }
    }
    // The chosen items themselves are not inside anything.
    let chosen = all;
    while let Some(folder) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            all.is_part = true;
            continue;
        };
        for entry in entries.flatten() {
            if cancel.is_stopped() {
                return;
            }
            match entry.metadata() {
                Ok(data) => add(&mut all, &data, entry.path(), &mut waiting),
                Err(_) => all.is_part = true,
            }
            if shown.elapsed() >= SHOW_EVERY {
                shown = Instant::now();
                events.send(Event::Contents(all));
            }
        }
    }
    all.folders -= if items.len() == 1 { chosen.folders } else { 0 };
    events.send(Event::Contents(Contents { is_done: true, ..all }));
}

fn add(all: &mut Contents, data: &fs::Metadata, path: ItemPath, waiting: &mut Vec<ItemPath>) {
    // A link is neither a folder nor a file with a size, and leads somewhere else.
    if data.is_dir() {
        all.folders += 1;
        waiting.push(path);
    } else {
        all.files += 1;
        all.bytes += data.len();
    }
}

#[cfg(test)]
#[path = "../tests/unit/properties.rs"]
mod tests;
