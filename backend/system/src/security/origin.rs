//! The mark that Windows puts on files from the internet, in a hidden stream of the file.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};

use crate::folders::long_path;

const STREAM: &str = ":Zone.Identifier";
/// Windows writes a few lines. More is not from Windows.
const MOST: u64 = 64 << 10;

/// Where a file came from, as the program that saved it wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// Windows asks before such a file is opened, or refuses it.
    pub is_blocked: bool,
    /// The address of the file itself.
    pub from: Option<String>,
    /// The page with the link to it.
    pub page: Option<String>,
}

impl Origin {
    /// The website, such as "example.com". The page with the link says more than the server that sent the file.
    pub fn site(&self) -> Option<String> {
        [&self.page, &self.from].into_iter().flatten().find_map(|address| host(address))
    }
}

/// `None` when the file has no mark.
pub fn origin(path: &Path) -> io::Result<Option<Origin>> {
    Ok(mark(path)?.map(|mark| read_mark(&mark)))
}

/// The mark as it is written. `None` also on drives that cannot keep one.
pub(crate) fn mark(path: &Path) -> io::Result<Option<String>> {
    let file = match File::open(stream(path)?) {
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidFilename) => return Ok(None),
        file => file?,
    };
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// As browsers do: Windows warns before it runs a file from another computer. Not every drive can keep the mark.
pub fn mark_as_foreign(path: &Path) {
    let _ = stream(path).and_then(|stream| fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n"));
}

/// Writes the mark, or takes it away. The date of the file stays.
pub(crate) fn set_mark(path: &Path, mark: Option<&str>) -> io::Result<()> {
    let changed = fs::metadata(path)?.modified()?;
    match mark {
        Some(mark) => File::create(stream(path)?)?.write_all(mark.as_bytes())?,
        None => match fs::remove_file(stream(path)?) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            removed => removed?,
        },
    }
    let long = long_path(path).map_err(|_| ErrorKind::InvalidFilename)?;
    let file =
        OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(long);
    // Only a date, and the mark itself is right.
    let _ = file.and_then(|file| file.set_modified(changed));
    Ok(())
}

fn stream(path: &Path) -> io::Result<PathBuf> {
    let mut stream = long_path(path).map_err(|_| ErrorKind::InvalidFilename)?.into_os_string();
    stream.push(STREAM);
    Ok(stream.into())
}

fn read_mark(mark: &str) -> Origin {
    let value = |name: &str| {
        mark.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim().eq_ignore_ascii_case(name) && !value.trim().is_empty()).then(|| value.trim().to_owned())
        })
    };
    let zone = value("ZoneId").and_then(|zone| zone.parse::<u32>().ok());
    // 3 is the internet and 4 are places the user does not trust.
    Origin { is_blocked: zone.is_some_and(|zone| zone >= 3), from: value("HostUrl"), page: value("ReferrerUrl") }
}

fn host(address: &str) -> Option<String> {
    let address = address.trim();
    let rest = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    // A name and password may stand in front, and a port behind.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_start_matches("www.").to_lowercase();
    (!host.is_empty()).then_some(host)
}

#[cfg(test)]
#[path = "../../tests/unit/security/origin.rs"]
mod tests;
