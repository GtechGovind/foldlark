//! What Windows remembers about recent use, and whether those items are still there.
//!
//! Only reads. Nothing here changes Windows' own lists.

use super::AppsError;
use crate::{
    drives::{has_letter, hide_no_disk_window},
    folders::long_path,
    media::use_com,
};
use backend_core::items::{ItemKind, ItemPath};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::{LazyLock, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME, MAX_PATH},
        Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FileTimeToLocalFileTime, GetDriveTypeW, LocalFileTimeToFileTime, WIN32_FIND_DATAW,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ},
            Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumValueW, RegOpenKeyExW},
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
            FOLDERID_Recent, FOLDERID_Videos, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{HSTRING, Interface, PWSTR},
};

/// Windows keeps about 150. The newest are enough.
const MOST_ITEMS: usize = 200;
/// A network folder that needs longer counts as not reachable now.
const NETWORK_LIMIT: Duration = Duration::from_millis(300);
/// Windows counts time in steps of 100 ns since 1601. This is 1970.
const STEPS_BEFORE_1970: u64 = 116_444_736_000_000_000;
const STEPS_PER_DAY: u64 = 24 * 60 * 60 * 10_000_000;

const START_PLACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
/// One list for programs and one for their shortcuts.
const START_LISTS: [&str; 2] = ["{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}", "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}"];

/// A file or folder from Windows' recent items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentItem {
    /// The real place, not the shortcut in the recent list.
    pub path: ItemPath,
    pub kind: ItemKind,
    pub opened: SystemTime,
}

/// Windows' recent items, newest first. Empty when the user switched the list off.
///
/// The items themselves are not touched, so a dead network folder costs nothing.
pub fn recent_items(stopped: &dyn Fn() -> bool) -> Result<Vec<RecentItem>, AppsError> {
    read_shortcuts(&known_folder(&FOLDERID_Recent)?, stopped)
}

/// Where Windows keeps downloads, also when the user moved that folder.
pub fn downloads_folder() -> Option<PathBuf> {
    my_folder(MyFolder::Downloads)
}

/// One of the folders every user has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MyFolder {
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
}

/// Where it is now, also when the user moved it.
pub fn my_folder(folder: MyFolder) -> Option<PathBuf> {
    known_folder(match folder {
        MyFolder::Desktop => &FOLDERID_Desktop,
        MyFolder::Documents => &FOLDERID_Documents,
        MyFolder::Downloads => &FOLDERID_Downloads,
        MyFolder::Music => &FOLDERID_Music,
        MyFolder::Pictures => &FOLDERID_Pictures,
        MyFolder::Videos => &FOLDERID_Videos,
    })
    .ok()
}

fn known_folder(id: &windows::core::GUID) -> windows::core::Result<PathBuf> {
    // SAFETY: Windows gives text that ends with a zero, and we free it after copying.
    unsafe {
        let text: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let folder = PathBuf::from(OsString::from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.0.cast()));
        Ok(folder)
    }
}

fn read_shortcuts(folder: &Path, stopped: &dyn Fn() -> bool) -> Result<Vec<RecentItem>, AppsError> {
    use_com();
    let entries = fs::read_dir(folder).map_err(|_| AppsError::Windows)?.flatten();
    let mut links: Vec<(SystemTime, PathBuf)> = entries
        .filter(|entry| Path::new(&entry.file_name()).extension().is_some_and(|ending| ending == "lnk"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    links.sort_unstable_by(|a, b| b.cmp(a));
    let mut items = Vec::new();
    for (opened, link) in links.into_iter().take(MOST_ITEMS) {
        if stopped() {
            break;
        }
        // A shortcut without a file behind it, such as a Settings page, is left out.
        if let Ok(Some((path, kind))) = target(&link) {
            items.push(RecentItem { path, kind, opened });
        }
    }
    Ok(items)
}

/// Where a shortcut leads, as it says itself. Nothing is searched or repaired.
fn target(link: &Path) -> Result<Option<(ItemPath, ItemKind)>, windows::core::Error> {
    let mut path = [0; MAX_PATH as usize];
    let mut about = WIN32_FIND_DATAW::default();
    // SAFETY: the texts and buffers outlive the calls, and `path` is passed with its length.
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.cast::<IPersistFile>()?.Load(&HSTRING::from(link), STGM_READ)?;
        shortcut.GetPath(&mut path, &mut about, 0)?;
    }
    let length = path.iter().position(|unit| *unit == 0).unwrap_or(path.len());
    let is_folder = about.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let kind = if is_folder { ItemKind::Folder } else { ItemKind::File };
    Ok((length > 0).then(|| (OsString::from_wide(&path[..length]).into(), kind)))
}

/// When apps were last started, by launch id or by the file name of their shortcut, in small letters.
///
/// Windows does not know this for every app, and knows none when the user switched its tracking off.
pub fn last_starts() -> HashMap<String, SystemTime> {
    let mut starts = HashMap::new();
    for list in START_LISTS {
        let place = format!(r"{START_PLACE}\{list}\Count");
        for (name, data) in registry_values(&place) {
            if let Some(time) = start_time(&data) {
                let name = turn_letters(&name).to_lowercase();
                let shortcut = name.rsplit('\\').next().filter(|file| file.ends_with(".lnk"));
                let newest = starts.entry(shortcut.unwrap_or(&name).to_owned()).or_insert(time);
                *newest = time.max(*newest);
            }
        }
    }
    starts
}

/// Windows writes these names with every letter moved by 13 places.
fn turn_letters(name: &str) -> String {
    let turn = |letter: char, first: u8| char::from((letter as u8 - first + 13) % 26 + first);
    name.chars()
        .map(|letter| match letter {
            'a'..='z' => turn(letter, b'a'),
            'A'..='Z' => turn(letter, b'A'),
            _ => letter,
        })
        .collect()
}

/// The last start is 8 bytes at position 60. Zero means never.
fn start_time(data: &[u8]) -> Option<SystemTime> {
    let steps = u64::from_le_bytes(*data.get(60..68)?.first_chunk()?);
    from_steps(steps)
}

fn registry_values(place: &str) -> Vec<(String, Vec<u8>)> {
    let mut key = HKEY::default();
    // SAFETY: the text outlives the call, and `key` is closed below.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(place), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut values = Vec::new();
    for index in 0.. {
        let mut name = [0; 1024];
        let mut data = [0; 128];
        let (mut name_length, mut data_length) = (name.len() as u32, data.len() as u32);
        // SAFETY: both buffers are passed with their lengths.
        let result = unsafe {
            RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
                None,
                None,
                Some(data.as_mut_ptr()),
                Some(&mut data_length),
            )
        };
        if result == ERROR_MORE_DATA {
            // Windows keeps a large value of its own in the middle of these lists. The rest still counts.
            continue;
        }
        if result != ERROR_SUCCESS {
            break;
        }
        values.push((String::from_utf16_lossy(&name[..name_length as usize]), data[..data_length as usize].to_vec()));
    }
    // SAFETY: opened above and not used again.
    let _ = unsafe { RegCloseKey(key) };
    values
}

/// Midnight at the start of today, in the user's own time zone.
pub fn start_of_today() -> SystemTime {
    let now = SystemTime::now();
    let midnight = |now| {
        let mut local = FILETIME::default();
        let mut midnight = FILETIME::default();
        // SAFETY: all pointers are to values that outlive the calls.
        unsafe {
            FileTimeToLocalFileTime(&to_file_time(now), &mut local).ok()?;
            let steps = steps(local);
            LocalFileTimeToFileTime(&split(steps - steps % STEPS_PER_DAY), &mut midnight).ok()?;
        }
        from_steps(steps(midnight))
    };
    midnight(now).unwrap_or(now)
}

fn to_file_time(time: SystemTime) -> FILETIME {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() / 100;
    split(u64::try_from(since).unwrap_or_default() + STEPS_BEFORE_1970)
}

fn split(steps: u64) -> FILETIME {
    FILETIME { dwLowDateTime: steps as u32, dwHighDateTime: (steps >> 32) as u32 }
}

fn steps(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn from_steps(steps: u64) -> Option<SystemTime> {
    let since = steps.checked_sub(STEPS_BEFORE_1970)?;
    UNIX_EPOCH.checked_add(Duration::from_micros(since / 10))
}

/// What a quick look at an item found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    There {
        kind: ItemKind,
        modified: Option<SystemTime>,
    },
    Gone,
    /// The drive or network folder does not answer now, so the item may still exist.
    Unreachable,
}

/// Looks whether an item is still there. A network folder gets a moment to answer and is never waited for longer.
pub fn look(path: &Path) -> Look {
    let Some(root) = network_root(path) else { return look_at_disk(path) };
    /// Network folders that are being asked, and since when. One thread for each, also when it is dead.
    static ASKED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);
    let asked = || ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        let mut list = asked();
        match list.get(&root) {
            Some(since) if since.elapsed() >= NETWORK_LIMIT => return Look::Unreachable,
            Some(_) => {
                drop(list);
                thread::sleep(Duration::from_millis(5));
            }
            None => {
                list.insert(root.clone(), Instant::now());
                break;
            }
        }
    }
    let (sender, answer) = mpsc::channel();
    let (path, asked_root) = (path.to_owned(), root.clone());
    let started = thread::Builder::new().name("look".into()).spawn(move || {
        let look = look_at_disk(&path);
        asked().remove(&asked_root);
        // Nobody waits any more after the limit.
        let _ = sender.send(look);
    });
    if started.is_err() {
        asked().remove(&root);
    }
    answer.recv_timeout(NETWORK_LIMIT).unwrap_or(Look::Unreachable)
}

/// Whether looking at `path` would use the network.
pub fn is_on_network(path: &Path) -> bool {
    network_root(path).is_some()
}

fn network_root(path: &Path) -> Option<String> {
    const NETWORK_DRIVE: u32 = 4;
    let Some(Component::Prefix(prefix)) = path.components().next() else { return None };
    match prefix.kind() {
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            Some(format!(r"{}\{}", server.to_string_lossy(), share.to_string_lossy()).to_lowercase())
        }
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = format!(r"{}:\", char::from(letter).to_ascii_uppercase());
            // SAFETY: the text lives until the call returns. Windows answers from memory.
            (unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } == NETWORK_DRIVE).then_some(root)
        }
        _ => None,
    }
}

fn look_at_disk(path: &Path) -> Look {
    hide_no_disk_window();
    if let Some(Component::Prefix(prefix)) = path.components().next()
        && let Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) = prefix.kind()
        && !has_letter(letter)
    {
        return Look::Unreachable;
    }
    let Ok(path) = long_path(path) else { return Look::Gone };
    match fs::metadata(path) {
        Ok(found) => {
            let kind = if found.is_dir() { ItemKind::Folder } else { ItemKind::File };
            Look::There { kind, modified: found.modified().ok() }
        }
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Look::Gone,
        Err(_) => Look::Unreachable,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/apps/recent.rs"]
mod tests;
