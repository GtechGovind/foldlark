//! What a file has beside its content and its name: hidden streams and other names.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::{ERROR_HANDLE_EOF, ERROR_INVALID_PARAMETER, HANDLE},
        Storage::FileSystem::{
            FindClose, FindFirstFileNameW, FindFirstStreamW, FindNextFileNameW, FindNextStreamW,
            FindStreamInfoStandard, GetVolumePathNameW, WIN32_FIND_STREAM_DATA,
        },
    },
    core::{Error, HSTRING, PWSTR},
};

use super::{FolderError, long_path};

const LONGEST: usize = 32 << 10;

/// More text or data that belongs to a file and that lists of files do not show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// Such as `Zone.Identifier`.
    pub name: String,
    pub size: u64,
    /// To open it like a file.
    pub path: PathBuf,
}

/// The hidden streams, without the content itself. Empty on drives that have none.
pub fn streams(path: &Path) -> Result<Vec<Stream>, FolderError> {
    let long = long_path(path)?;
    let text = HSTRING::from(long.as_path());
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let mut found = Vec::new();
    // SAFETY: the text and `data` outlive the calls, and the search is closed when `search` goes.
    unsafe {
        let first = FindFirstStreamW(&text, FindStreamInfoStandard, (&raw mut data).cast(), None);
        let search = match first {
            Ok(search) => Search(search),
            // A folder without any, or a drive that cannot have them.
            Err(error) if is(&error, ERROR_HANDLE_EOF) || is(&error, ERROR_INVALID_PARAMETER) => return Ok(found),
            Err(error) => return Err(error.into()),
        };
        loop {
            found.extend(stream(&long, &data));
            match FindNextStreamW(search.0, (&raw mut data).cast()) {
                Ok(()) => {}
                Err(error) if is(&error, ERROR_HANDLE_EOF) => return Ok(found),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

/// From a name such as `:note:$DATA`. The content itself is `::$DATA`.
fn stream(path: &Path, data: &WIN32_FIND_STREAM_DATA) -> Option<Stream> {
    let length = data.cStreamName.iter().position(|unit| *unit == 0).unwrap_or(data.cStreamName.len());
    let full = String::from_utf16_lossy(&data.cStreamName[..length]);
    let name = full.strip_prefix(':')?.strip_suffix(":$DATA")?;
    if name.is_empty() {
        return None;
    }
    let mut place = path.as_os_str().to_owned();
    place.push(":");
    place.push(name);
    Some(Stream { name: name.into(), size: data.StreamSize.unsigned_abs(), path: place.into() })
}

/// Every place where this same file is, with the given one. Deleting one leaves the others.
pub fn names(path: &Path) -> Result<Vec<PathBuf>, FolderError> {
    let text = HSTRING::from(long_path(path)?.as_path());
    let mut root = [0_u16; 512];
    let mut name = vec![0_u16; LONGEST];
    let mut found = Vec::new();
    // SAFETY: Windows writes at most the lengths we give, and the search is closed when `search` goes.
    unsafe {
        GetVolumePathNameW(&text, &mut root)?;
        let root = String::from_utf16_lossy(root.split(|unit| *unit == 0).next().unwrap_or_default());
        let root = root.trim_start_matches(r"\\?\").trim_end_matches('\\');
        let mut length = name.len() as u32;
        let search = Search(FindFirstFileNameW(&text, 0, &mut length, PWSTR(name.as_mut_ptr()))?);
        loop {
            let end = name.iter().position(|unit| *unit == 0).unwrap_or(name.len());
            found.push(PathBuf::from(format!("{root}{}", String::from_utf16_lossy(&name[..end]))));
            length = name.len() as u32;
            match FindNextFileNameW(search.0, &mut length, PWSTR(name.as_mut_ptr())) {
                Ok(()) => {}
                Err(error) if is(&error, ERROR_HANDLE_EOF) => return Ok(found),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn is(error: &Error, code: windows::Win32::Foundation::WIN32_ERROR) -> bool {
    error.code() == code.to_hresult()
}

struct Search(HANDLE);

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed once.
        let _ = unsafe { FindClose(self.0) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/streams.rs"]
mod tests;
