//! Reads what is on a memory card or on a phone, both in the same way.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use backend_core::{
    items::{ItemPath, Taken, is_photo},
    operations::names::clean_name,
};
pub use backend_system::drives::{Phone, PhoneItem};
use backend_system::{
    drives::OpenPhone,
    folders::sum_up_and_see,
    media::{clock_at, photo_taken, time_of},
    operations::OperationError,
};

use crate::photos::day_of_path;

/// Where every camera puts its photos.
const PHOTOS: &str = "DCIM";
const PART: usize = 1 << 20;

/// What photos can come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A drive with the folder of a camera.
    Card(PathBuf),
    Phone(Phone),
}

/// One import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub from: Source,
    pub what: What,
    pub to: ItemPath,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// All photos and videos that are not here yet, each to the folder of its day. `undated` is the name of the
    /// folder for the others.
    New { undated: String },
    /// These files and folders of a phone, as they are.
    These(Vec<PhoneItem>),
}

/// One file on a camera.
#[derive(Clone, Debug)]
pub struct Shot {
    /// Its path on a card, its number on a phone.
    pub id: String,
    pub name: String,
    pub size: u64,
    pub taken: Option<Taken>,
    /// The date the new file gets.
    pub modified: Option<SystemTime>,
    /// In which folders it was, below what the user chose.
    pub below: PathBuf,
}

pub trait Camera {
    /// Finds the files. It stops when `stopped`, and then what came is not all.
    fn shots(
        &self,
        what: &What,
        stopped: &dyn Fn() -> bool,
        on_shot: &mut dyn FnMut(Shot),
    ) -> Result<(), OperationError>;

    /// Gives the content part by part, until `on_part` returns false. False when that ended it.
    fn read(&self, shot: &Shot, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, OperationError>;

    /// Whether it can still be read. A phone that locked itself is there, but shows nothing.
    fn is_there(&self) -> bool;
}

pub fn open(source: &Source) -> Result<Box<dyn Camera>, OperationError> {
    match source {
        Source::Card(root) if root.is_dir() => Ok(Box::new(Card(root.clone()))),
        Source::Card(_) => Err(OperationError::DriveGone),
        Source::Phone(phone) => match OpenPhone::open(&phone.id) {
            Ok(phone) => Ok(Box::new(phone)),
            Err(error) => Err(match OperationError::from(error) {
                OperationError::AccessDenied => OperationError::AccessDenied,
                _ => OperationError::DriveGone,
            }),
        },
    }
}

struct Card(PathBuf);

impl Camera for Card {
    fn shots(&self, _: &What, stopped: &dyn Fn() -> bool, on_shot: &mut dyn FnMut(Shot)) -> Result<(), OperationError> {
        let mut start = Vec::new();
        sum_up_and_see(&[self.0.join(PHOTOS)], stopped, &mut |_, found| {
            let Some(found) = found.filter(|found| is_photo(&found.name.to_string_lossy())) else { return };
            let path = found.path();
            let read = photo_taken(&path, &mut start).ok().flatten();
            // A camera writes the file when it takes the picture, so its date is right too.
            let taken = read.or_else(|| day_of_path(&path)).or_else(|| clock_at(found.modified?));
            on_shot(Shot {
                name: found.name.to_string_lossy().into_owned(),
                size: found.size,
                taken,
                modified: found.modified,
                below: PathBuf::new(),
                id: path.to_string_lossy().into_owned(),
            });
        });
        if self.is_there() { Ok(()) } else { Err(OperationError::DriveGone) }
    }

    fn read(&self, shot: &Shot, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, OperationError> {
        read_file(Path::new(&shot.id), on_part)
    }

    fn is_there(&self) -> bool {
        self.0.join(PHOTOS).is_dir()
    }
}

/// Gives a file part by part, until `on_part` returns false.
pub fn read_file(path: &Path, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, OperationError> {
    let mut file = File::open(path)?;
    let mut part = vec![0; PART];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(true),
            length if !on_part(&part[..length]) => return Ok(false),
            _ => {}
        }
    }
}

impl Camera for OpenPhone {
    fn shots(
        &self,
        what: &What,
        stopped: &dyn Fn() -> bool,
        on_shot: &mut dyn FnMut(Shot),
    ) -> Result<(), OperationError> {
        let (mut folders, only_photos) = match what {
            What::New { .. } => (self.photo_folders(stopped)?, true),
            What::These(items) => {
                let (folders, files): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|item| item.is_folder);
                files.into_iter().for_each(|file| on_shot(shot_of(file, PathBuf::new())));
                (folders.into_iter().map(|folder| (folder.id, clean_name(&folder.name).into())).collect(), false)
            }
        };
        while let Some((id, below)) = folders.pop() {
            let mut deeper = Vec::new();
            self.inside(Some(&id), stopped, &mut |item| {
                if item.is_folder {
                    deeper.push((item.id, below.join(clean_name(&item.name))));
                } else if !only_photos || is_photo(&item.name) {
                    on_shot(shot_of(item, below.clone()));
                }
            })?;
            folders.append(&mut deeper);
            if stopped() {
                break;
            }
        }
        Ok(())
    }

    fn read(&self, shot: &Shot, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, OperationError> {
        Ok(OpenPhone::read(self, &shot.id, on_part)?)
    }

    fn is_there(&self) -> bool {
        let mut has_storage = false;
        self.inside(None, &|| false, &mut |_| has_storage = true).is_ok() && has_storage
    }
}

trait PhotoFolders {
    fn photo_folders(&self, stopped: &dyn Fn() -> bool) -> Result<Vec<(String, PathBuf)>, OperationError>;
}

impl PhotoFolders for OpenPhone {
    /// The camera folder in each part of its memory, or all of it for a camera that has none.
    fn photo_folders(&self, stopped: &dyn Fn() -> bool) -> Result<Vec<(String, PathBuf)>, OperationError> {
        let mut storages = Vec::new();
        self.inside(None, stopped, &mut |item| storages.push(item.id))?;
        if storages.is_empty() && !stopped() {
            // This is how a locked phone looks.
            return Err(OperationError::AccessDenied);
        }
        let mut photos = Vec::new();
        for storage in &storages {
            self.inside(Some(storage), stopped, &mut |item| {
                if item.is_folder && item.name.eq_ignore_ascii_case(PHOTOS) {
                    photos.push(item.id);
                }
            })?;
        }
        let folders = if photos.is_empty() { storages } else { photos };
        Ok(folders.into_iter().map(|id| (id, PathBuf::new())).collect())
    }
}

fn shot_of(item: PhoneItem, below: PathBuf) -> Shot {
    let taken = item.taken.or_else(|| backend_core::items::taken_in_name(&item.name));
    Shot { modified: taken.and_then(time_of), id: item.id, name: item.name, size: item.size, taken, below }
}

/// Drives of cameras keep only every second second.
pub fn is_same_time(one: Option<SystemTime>, other: Option<SystemTime>) -> bool {
    let (Some(one), Some(other)) = (one, other) else { return false };
    let apart = one.duration_since(other).unwrap_or_else(|error| error.duration());
    apart <= Duration::from_secs(2)
}
