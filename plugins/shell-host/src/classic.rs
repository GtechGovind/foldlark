//! Classic add-ons: a class that fills a menu of Windows and is told which entry was chosen.

use std::os::windows::ffi::OsStrExt;

use plugin_api::shell::{Choice, Entry, Target};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Registry::{HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW},
        },
        UI::{
            Shell::{
                CMF_EXPLORE, CMF_ITEMMENU, CMF_NODEFAULT, CMF_SYNCCASCADEMENU, CMIC_MASK_PTINVOKE,
                CMINVOKECOMMANDINFOEX, IContextMenu, IContextMenu2, IContextMenu3, IShellExtInit, SEE_MASK_UNICODE,
            },
            WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, SW_SHOWNORMAL, WM_INITMENUPOPUP},
        },
    },
    core::{GUID, HSTRING, IUnknown, Interface, PCSTR, PCWSTR},
};

use crate::{
    add_ons::{braces, parse},
    entries,
    files::Files,
    kinds::kinds,
    windows_of_others::Owner,
};

const FIRST: u32 = 1;
const LAST: u32 = 0x7fff;

/// What the add-on `class`, registered for `kind`, has for these files.
pub fn entries(class: &GUID, kind: &str, files: &Files) -> Result<Vec<Entry>, &'static str> {
    // SAFETY: this thread is ready for objects of Windows.
    let object = unsafe { CoCreateInstance(class, None, CLSCTX_ALL) }.map_err(|_| "no_add_on")?;
    Ok(Filled::by(&object, kind, files)?.entries(&braces(class)))
}

/// Runs the entry `number` of an add-on, if it still has the same name.
pub fn run(class: &str, target: &Target, number: u32, label: &str) -> Result<(), &'static str> {
    let id = parse(class).ok_or("no_add_on")?;
    let files = Files::of(target).map_err(|_| "not_found")?;
    let kind = kinds(target).into_iter().next().unwrap_or_default();
    // SAFETY: this thread is ready for objects of Windows.
    let object = unsafe { CoCreateInstance(&id, None, CLSCTX_ALL) }.map_err(|_| "no_add_on")?;
    let filled = Filled::by(&object, &kind, &files)?;
    let entries = filled.entries(class);
    let entry = entries::find(&entries, number, label).ok_or("changed")?;
    let Choice::Classic { number, .. } = entry.choice else { return Err("changed") };
    let owner = Owner::new()?;
    filled.run(number, target, owner.0)
}

/// A menu with the entries of one add-on.
struct Filled {
    add_on: IContextMenu,
    menu: HMENU,
}

impl Filled {
    fn by(object: &IUnknown, kind: &str, files: &Files) -> Result<Self, &'static str> {
        let failed = |_| "failed";
        let kind = Kind::open(kind);
        // SAFETY: all objects and names live through the calls.
        unsafe {
            // A few need no files.
            if let Ok(start) = object.cast::<IShellExtInit>() {
                let data = files.data().map_err(failed)?;
                start.Initialize(Some(files.folder.as_ptr()), data.as_ref(), Some(kind.0)).map_err(failed)?;
            }
            let add_on: IContextMenu = object.cast().map_err(failed)?;
            let filled = Self { add_on, menu: CreatePopupMenu().map_err(failed)? };
            let place = if files.items.is_empty() { CMF_NODEFAULT } else { CMF_ITEMMENU };
            let how = CMF_EXPLORE | CMF_SYNCCASCADEMENU | place;
            filled.add_on.QueryContextMenu(filled.menu, 0, FIRST, LAST, how).ok().map_err(failed)?;
            Ok(filled)
        }
    }

    fn entries(&self, class: &str) -> Vec<Entry> {
        let choice = |number, label: &str| Choice::Classic { class: class.into(), number, label: label.into() };
        entries::read(self.menu, &|menu, at| self.fill(menu, at), &choice)
    }

    /// Tells the add-on that a list below is about to open.
    fn fill(&self, menu: HMENU, at: usize) {
        let (menu, at) = (WPARAM(menu.0 as usize), LPARAM(at as isize));
        // SAFETY: the add-on and its menu are alive. One that does not listen has filled the list already.
        unsafe {
            if let Ok(third) = self.add_on.cast::<IContextMenu3>() {
                let _ = third.HandleMenuMsg2(WM_INITMENUPOPUP, menu, at, None);
            } else if let Ok(second) = self.add_on.cast::<IContextMenu2>() {
                let _ = second.HandleMenuMsg(WM_INITMENUPOPUP, menu, at);
            }
        }
    }

    fn run(&self, number: u32, target: &Target, owner: HWND) -> Result<(), &'static str> {
        let number = number.checked_sub(FIRST).ok_or("changed")? as usize;
        let folder = HSTRING::from(target.folder.as_path());
        // Old add-ons read only this one. A folder it cannot write is left out.
        let plain: Option<Vec<u8>> =
            target.folder.as_os_str().encode_wide().map(|unit| u8::try_from(unit).ok()).collect();
        let plain = plain.filter(|text| text.is_ascii()).map(|text| [&text[..], &[0]].concat());
        let mut info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
            hwnd: owner,
            // A small number in place of a text says which entry it is.
            lpVerb: PCSTR(number as *const u8),
            lpVerbW: PCWSTR(number as *const u16),
            lpDirectory: PCSTR(plain.as_ref().map_or(std::ptr::null(), |text| text.as_ptr())),
            lpDirectoryW: PCWSTR(folder.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: `info` has its size set, and everything it points to lives through the call.
        unsafe {
            // Without the pointer's place, the corner is used.
            let _ = GetCursorPos(&mut info.ptInvoke);
            self.add_on.InvokeCommand((&raw const info).cast()).map_err(|error| crate::reason(&error))
        }
    }
}

impl Drop for Filled {
    fn drop(&mut self) {
        // SAFETY: made by us, and its entries were copied.
        let _ = unsafe { DestroyMenu(self.menu) };
    }
}

/// The open key of a kind of files, which some add-ons want to see.
pub struct Kind(pub HKEY);

impl Kind {
    pub fn open(kind: &str) -> Self {
        let mut key = HKEY::default();
        // SAFETY: the name and `key` outlive the call. When it fails, `key` stays empty, which is allowed.
        let _ = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(kind), None, KEY_READ, &mut key) };
        Self(key)
    }
}

impl Drop for Kind {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed once. An empty one is only refused.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

#[cfg(test)]
#[path = "../tests/unit/classic.rs"]
mod tests;
