//! Older copies of a file or folder that Windows kept: restore points and backups of a drive, and File History.

use std::{
    collections::HashSet,
    env,
    fs::{self, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows::{
    Wdk::Storage::FileSystem::NtFsControlFile,
    Win32::{
        Foundation::{FILETIME, HANDLE, SYSTEMTIME},
        Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, SYNCHRONIZE},
        System::{IO::IO_STATUS_BLOCK, Time::SystemTimeToFileTime},
    },
};

use crate::folders::FolderError;

/// Asks a share which older states of its drive exist.
const FSCTL_SRV_ENUMERATE_SNAPSHOTS: u32 = 0x14_4064;
/// Room for a few thousand of them.
const ANSWER: usize = 256 << 10;

/// In seconds.
const FROM_1601_TO_1970: u64 = 11_644_473_600;

/// An older copy of one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// Where it can be read and copied from. Nothing can be written there.
    pub path: PathBuf,
    /// When Windows kept it.
    pub kept: SystemTime,
    pub modified: Option<SystemTime>,
    pub is_folder: bool,
    pub size: u64,
}

/// The older copies of `path` that differ from each other, the newest first. The item itself may be gone.
pub fn versions(path: &Path, stopped: &dyn Fn() -> bool) -> Result<Vec<Version>, FolderError> {
    let mut all = Vec::new();
    if let Some(share) = share_of(path) {
        // Without the share of the drive, only File History can have some.
        for name in snapshots(&share).unwrap_or_default() {
            if stopped() {
                return Ok(Vec::new());
            }
            all.extend(time_of(&name).and_then(|kept| look(share_with(&share, &name, path)?, kept)));
        }
    }
    all.extend(kept_by_history(path));
    Ok(different(all))
}

fn look(path: PathBuf, kept: SystemTime) -> Option<Version> {
    let data = fs::metadata(&path).ok()?;
    let size = if data.is_dir() { 0 } else { data.file_size() };
    Some(Version { path, kept, modified: data.modified().ok(), is_folder: data.is_dir(), size })
}

/// Many states of a drive hold the same old file. Only the newest of the same ones stays.
fn different(mut all: Vec<Version>) -> Vec<Version> {
    all.sort_by_key(|version| std::cmp::Reverse(version.kept));
    let mut seen = HashSet::new();
    all.retain(|version| seen.insert((version.modified, version.size)));
    all
}

/// The share that leads to the drive of `path`: Windows gives every drive one, only for this PC.
fn share_of(path: &Path) -> Option<PathBuf> {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return None };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            Some(PathBuf::from(format!(r"\\localhost\{}$\", char::from(letter))))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            Some(PathBuf::from(format!(r"\\{}\{}\", server.to_string_lossy(), share.to_string_lossy())))
        }
        _ => None,
    }
}

/// The place of `path` in one older state, such as `\\localhost\C$\@GMT-2026.12.01-10.00.00\Users`.
fn share_with(share: &Path, snapshot: &str, path: &Path) -> Option<PathBuf> {
    // Behind the drive and its backslash.
    let inside: PathBuf = path.components().skip(2).collect();
    let is_plain = |part: Component| matches!(part, Component::Normal(_));
    inside.components().all(is_plain).then(|| share.join(snapshot).join(inside))
}

fn snapshots(share: &Path) -> Option<Vec<String>> {
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(share)
        .ok()?;
    let mut answer = vec![0_u8; ANSWER];
    let mut status = IO_STATUS_BLOCK::default();
    // SAFETY: the folder is open and waits for its answers, and Windows writes at most the length we give.
    let asked = unsafe {
        NtFsControlFile(
            HANDLE(folder.as_raw_handle()),
            None,
            None,
            None,
            &mut status,
            FSCTL_SRV_ENUMERATE_SNAPSHOTS,
            None,
            0,
            Some(answer.as_mut_ptr().cast()),
            answer.len() as u32,
        )
    };
    asked.ok().ok()?;
    Some(read_names(&answer))
}

/// The answer starts with how many there are, how many are in it, and how long the names are.
fn read_names(answer: &[u8]) -> Vec<String> {
    let Some(names) = answer.get(12..) else { return Vec::new() };
    let units: Vec<u16> = names.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    units.split(|unit| *unit == 0).take_while(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
}

/// From `@GMT-2026.12.01-10.00.00`.
fn time_of(name: &str) -> Option<SystemTime> {
    let (day, time) = name.strip_prefix("@GMT-")?.split_once('-')?;
    moment(day, time, '.', '.')
}

fn moment(day: &str, time: &str, in_day: char, in_time: char) -> Option<SystemTime> {
    let numbers = |text: &str, sign| -> Option<[u16; 3]> {
        let parts: Option<Vec<u16>> = text.split(sign).map(|part| part.parse().ok()).collect();
        parts?.try_into().ok()
    };
    let ([year, month, day], [hour, minute, second]) = (numbers(day, in_day)?, numbers(time, in_time)?);
    let parts = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        wSecond: second,
        ..Default::default()
    };
    let mut time = FILETIME::default();
    // SAFETY: both outlive the call. Windows refuses dates that do not exist.
    unsafe { SystemTimeToFileTime(&parts, &mut time) }.ok()?;
    let ticks = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    UNIX_EPOCH.checked_add(Duration::from_secs((ticks / 10_000_000).checked_sub(FROM_1601_TO_1970)?))
}

fn kept_by_history(path: &Path) -> Vec<Version> {
    let settings = env::var_os("LOCALAPPDATA")
        .map(|folder| PathBuf::from(folder).join(r"Microsoft\Windows\FileHistory\Configuration\Config1.xml"));
    // Without this file the user never turned it on.
    let place = settings.and_then(|file| fs::read_to_string(file).ok()).and_then(|text| history_place(&text));
    place.map(|place| in_history(&place, path)).unwrap_or_default()
}

/// Where File History keeps the files of this user on this PC.
fn history_place(settings: &str) -> Option<PathBuf> {
    let value = |name: &str| {
        let (_, rest) = settings.split_once(&format!("<{name}>"))?;
        let (value, _) = rest.split_once('<')?;
        Some(value.replace("&amp;", "&").replace("&apos;", "'")).filter(|value| !value.is_empty())
    };
    let (target, user, pc) = (value("TargetUrl")?, value("UserName")?, value("PCName")?);
    let place = Path::new(&target);
    place.is_absolute().then(|| place.join("FileHistory").join(user).join(pc).join("Data"))
}

/// The copies have names such as `letter (2026_12_01 10_00_00 UTC).txt`, in the same folders as the files.
fn in_history(place: &Path, path: &Path) -> Vec<Version> {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return Vec::new() };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else { return Vec::new() };
    let inside: PathBuf = path.components().skip(2).collect();
    let folder = place.join(char::from(letter).to_string()).join(inside.parent().unwrap_or(Path::new("")));
    let (stem, ending) = (text(path.file_stem()), text(path.extension()));
    let copy = |entry: fs::DirEntry| {
        let file = entry.path();
        let kept = text(file.file_stem());
        let time = kept.strip_prefix(&stem)?.strip_prefix(" (")?.strip_suffix(" UTC)")?;
        let is_same_kind = text(file.extension()).eq_ignore_ascii_case(&ending);
        let (day, time) = time.split_once(' ').filter(|_| is_same_kind)?;
        look(file, moment(day, time, '_', '_')?)
    };
    fs::read_dir(folder).into_iter().flatten().flatten().filter_map(copy).collect()
}

fn text(part: Option<&std::ffi::OsStr>) -> String {
    part.unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../../tests/unit/drives/versions.rs"]
mod tests;
