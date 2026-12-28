//! Files on this PC.

use std::{
    fmt, fs,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use backend_core::items::ItemKind;
use backend_system::operations::OperationError;
use plugin_api::remote::Entry;
use windows::{
    Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
    core::HSTRING,
};

use crate::session::{NOT_FOUND, Problem};

/// One of our own codes on its way through a reader.
#[derive(Debug)]
pub struct Inner(pub Problem);

impl fmt::Display for Inner {
    fn fmt(&self, words: &mut fmt::Formatter) -> fmt::Result {
        words.write_str(self.0)
    }
}

impl std::error::Error for Inner {}

pub fn problem(error: &io::Error) -> Problem {
    if let Some(inner) = error.get_ref().and_then(|error| error.downcast_ref::<Inner>()) {
        return inner.0;
    }
    let known = error.raw_os_error().map(|code| OperationError::from(io::Error::from_raw_os_error(code)));
    known.map_or(crate::session::FAILED, |error| error.code())
}

pub fn look(path: &Path) -> Result<Option<Entry>, Problem> {
    let own = match path.symlink_metadata() {
        Ok(own) => own,
        Err(error) if problem(&error) == NOT_FOUND => return Ok(None),
        Err(error) => return Err(problem(&error)),
    };
    let is_link = own.is_symlink();
    // A link that points nowhere stays as it is.
    let look = if is_link { path.metadata().unwrap_or(own) } else { own };
    let kind = if look.is_dir() { ItemKind::Folder } else { ItemKind::File };
    Ok(Some(Entry {
        // A name that is no Unicode could not come back.
        name: path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned(),
        kind,
        size: if kind == ItemKind::Folder { 0 } else { look.len() },
        modified: look.modified().ok(),
        is_link,
        mode: None,
    }))
}

pub fn list(folder: &Path) -> Result<Vec<Entry>, Problem> {
    let mut entries = Vec::new();
    for item in fs::read_dir(folder).map_err(|error| problem(&error))? {
        let path = item.map_err(|error| problem(&error))?.path();
        if path.file_name().is_none_or(|name| name.to_str().is_none()) {
            return Err(crate::session::BAD_NAME);
        }
        entries.extend(look(&path)?);
    }
    Ok(entries)
}

pub fn open(path: &Path, from: u64) -> Result<File, Problem> {
    let open = || {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(from))?;
        Ok(file)
    };
    open().map_err(|error| problem(&error))
}

pub fn write(path: &Path, from: u64, input: &mut dyn Read) -> Result<(), Problem> {
    let mut write = || {
        let mut file = OpenOptions::new().write(true).create(true).truncate(false).open(path)?;
        file.set_len(from)?;
        file.seek(SeekFrom::Start(from))?;
        let mut piece = vec![0; 256 * 1024];
        loop {
            match input.read(&mut piece)? {
                0 => return file.sync_data(),
                size => file.write_all(&piece[..size])?,
            }
        }
    };
    write().map_err(|error| problem(&error))
}

pub fn new_folder(path: &Path) -> Result<(), Problem> {
    fs::create_dir(path).map_err(|error| problem(&error))
}

/// Gives a finished file its name and its date.
pub fn finish(part: &Path, to: &Path, modified: Option<SystemTime>, replace: bool) -> Result<(), Problem> {
    if let Some(modified) = modified {
        // The file is good without its date.
        let _ = OpenOptions::new().write(true).open(part).and_then(|file| file.set_modified(modified));
    }
    mark(part);
    if replace {
        return fs::rename(part, to).map_err(|error| problem(&error));
    }
    // SAFETY: both texts live through the call. Without a flag, Windows never replaces.
    let moved = unsafe { MoveFileExW(&long(part), &long(to), MOVE_FILE_FLAGS(0)) };
    moved.map_err(|error| OperationError::from(error).code())
}

/// As browsers do: a file from another computer is not started without a question. Not every drive can keep this.
fn mark(path: &Path) {
    let mut name = path.as_os_str().to_owned();
    name.push(":Zone.Identifier");
    let _ = fs::write(PathBuf::from(name), "[ZoneTransfer]\r\nZoneId=3\r\n");
}

/// Old calls end at 260 letters without this.
fn long(path: &Path) -> HSTRING {
    let text = path.as_os_str().to_string_lossy();
    if text.starts_with(r"\\?\") || text.starts_with(r"\\.\") {
        HSTRING::from(path)
    } else if let Some(share) = text.strip_prefix(r"\\") {
        HSTRING::from(format!(r"\\?\UNC\{share}"))
    } else {
        HSTRING::from(format!(r"\\?\{text}"))
    }
}

/// A file or an empty folder, or a link and not what it points to.
pub fn remove(path: &Path, kind: ItemKind) -> Result<(), Problem> {
    let is_folder = kind == ItemKind::Folder;
    let result = if is_folder { fs::remove_dir(path) } else { fs::remove_file(path) };
    result.map_err(
        |error| if is_folder && error.raw_os_error() == Some(145) { "folder_changed" } else { problem(&error) },
    )
}
