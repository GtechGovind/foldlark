//! The mark that says a file came from the internet. What comes out of a marked archive gets it too.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use backend_system::folders::long_path;
use windows::Win32::Foundation::{ERROR_INVALID_NAME, ERROR_INVALID_PARAMETER, WIN32_ERROR};

use crate::{
    error::{Code, io_code},
    parts,
};

/// A real one has a few lines.
const MOST: u64 = 16 << 10;

pub struct Mark(Vec<u8>);

impl Mark {
    /// The mark of `archive`, if it has one.
    pub fn of(archive: &Path) -> Result<Option<Self>, Code> {
        let first = parts::find(archive)?.swap_remove(0);
        let path = long_path(&first).map_err(|_| "bad_name")?;
        let mut mark = Vec::new();
        match File::open(stream(&path)).and_then(|file| file.take(MOST).read_to_end(&mut mark)) {
            Ok(_) => Ok(Some(Self(mark))),
            Err(error) if error.kind() == io::ErrorKind::NotFound || has_no_streams(&error) => Ok(None),
            Err(error) => Err(io_code(&error)),
        }
    }

    /// Marks a file that was just written. A drive without marks, such as most USB sticks, keeps none.
    pub fn put_on(&self, file: &Path) -> io::Result<()> {
        match fs::write(stream(file), &self.0) {
            Err(error) if !has_no_streams(&error) => Err(error),
            _ => Ok(()),
        }
    }
}

fn stream(file: &Path) -> PathBuf {
    let mut path = OsString::from(file);
    path.push(":Zone.Identifier");
    path.into()
}

fn has_no_streams(error: &io::Error) -> bool {
    let is = |code: WIN32_ERROR| error.raw_os_error() == Some(code.0.cast_signed());
    is(ERROR_INVALID_NAME) || is(ERROR_INVALID_PARAMETER)
}
