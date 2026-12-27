//! The folders of cloud services, as they told Windows when they were installed.
//!
//! Every provider puts its folder into the list of File Explorer in the same way, so none is named here.

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
            RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue,
            RegOpenKeyExW,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use crate::signal::{Signal, wait_any};

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace";
const CLASSES: &str = r"Software\Classes\CLSID";

/// The folder of one account of a cloud service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudRoot {
    /// Such as "OneDrive - Personal".
    pub name: String,
    pub folder: PathBuf,
}

/// The folders of all services that are set up now, by name.
pub fn cloud_roots() -> Vec<CloudRoot> {
    roots_in(LIST, CLASSES)
}

/// Calls `changed` now and each time a service comes or goes, until `stop` is set.
pub fn watch_cloud_roots(stop: &Signal, changed: &mut dyn FnMut(Vec<CloudRoot>)) -> io::Result<()> {
    let key = Key::open(LIST, KEY_READ.0 | KEY_NOTIFY.0)?;
    loop {
        let news = Signal::new()?;
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        // SAFETY: the key and the signal are open until this thread has waited for them or left.
        let asked = unsafe { RegNotifyChangeKeyValue(key.0, true, what, Some(news.handle()), true) };
        // Asked before looking, so that nothing is missed in between.
        changed(cloud_roots());
        ok(asked)?;
        if wait_any(&[stop.handle(), news.handle()], None) != Some(1) {
            return Ok(());
        }
    }
}

fn roots_in(list: &str, classes: &str) -> Vec<CloudRoot> {
    let Ok(key) = Key::open(list, KEY_READ.0) else { return Vec::new() };
    let mut roots: Vec<CloudRoot> =
        (0..).map_while(|at| key.name(at)).filter_map(|id| root(&format!(r"{classes}\{id}"))).collect();
    roots.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    // Some services leave the entry of an old version behind.
    let mut seen = HashSet::new();
    roots.retain(|root| seen.insert(root.folder.to_string_lossy().to_lowercase()));
    roots
}

fn root(class: &str) -> Option<CloudRoot> {
    // What the user hid in the list of File Explorer stays hidden here.
    if number(class, "System.IsPinnedToNameSpaceTree") == Some(0) {
        return None;
    }
    let folder = PathBuf::from(text(&format!(r"{class}\Instance\InitPropertyBag"), "TargetFolderPath")?);
    // Only the text is looked at, because a drive that sleeps would make everybody wait.
    let is_full = folder.is_absolute() && folder.parent() != Some(Path::new(""));
    let name = text(class, "").or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))?;
    is_full.then_some(CloudRoot { name, folder })
}

struct Key(HKEY);

impl Key {
    fn open(path: &str, access: u32) -> io::Result<Self> {
        let mut key = HKEY::default();
        let access = windows::Win32::System::Registry::REG_SAM_FLAGS(access);
        // SAFETY: the text and the place for the key outlive the call.
        ok(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, access, &raw mut key) })?;
        Ok(Self(key))
    }

    fn name(&self, at: u32) -> Option<String> {
        let mut name = [0; 256];
        let mut length = name.len() as u32;
        let place = Some(PWSTR(name.as_mut_ptr()));
        // SAFETY: the buffer is as long as said.
        let result = unsafe { RegEnumKeyExW(self.0, at, place, &raw mut length, None, None, None, None) };
        (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..length as usize]))
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn text(key: &str, value: &str) -> Option<String> {
    let mut room = vec![0_u16; 4096];
    let mut size = size_of_val(room.as_slice()) as u32;
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let place = Some(room.as_mut_ptr().cast());
    // SAFETY: the buffer is as long as said. Windows ends the text with a zero and puts in what is between `%`.
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, place, Some(&raw mut size))
    };
    let length = (size as usize / 2).saturating_sub(1);
    (result == ERROR_SUCCESS && length > 0).then(|| String::from_utf16_lossy(&room[..length]))
}

fn number(key: &str, value: &str) -> Option<u32> {
    let (mut number, mut size) = (0_u32, 4);
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let place = Some((&raw mut number).cast());
    // SAFETY: the number and its size outlive the call.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            place,
            Some(&raw mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(number)
}

fn ok(result: WIN32_ERROR) -> io::Result<()> {
    if result == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(result.0.cast_signed())) }
}

#[cfg(test)]
#[path = "../../tests/unit/network/cloud_roots.rs"]
mod tests;
