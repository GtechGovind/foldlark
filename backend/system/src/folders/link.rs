//! Where links and shortcuts lead, as they say themselves. Nothing is searched, repaired or asked over the network.

use std::{
    ffi::OsString,
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use backend_core::items::ItemKind;
use windows::{
    Win32::{
        Foundation::MAX_PATH,
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAW},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};

use crate::media::use_com;

/// The place behind a symbolic link, a junction or a shortcut file. `None` for everything else, and for a shortcut
/// that leads to no file.
pub fn link_target(path: &Path) -> Option<PathBuf> {
    if fs::symlink_metadata(path).ok()?.is_symlink() {
        let target = fs::read_link(path).ok()?;
        // It may be written from the folder of the link.
        return Some(plain(&path.parent()?.join(target)));
    }
    if !path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("lnk")) {
        return None;
    }
    use_com();
    shortcut_target(path).ok()?.map(|(target, _)| target)
}

/// Where a shortcut file leads, and what is there. The caller has set up COM.
pub(crate) fn shortcut_target(link: &Path) -> Result<Option<(PathBuf, ItemKind)>, windows::core::Error> {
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

/// Without `..` parts, and without the mark that Windows puts before long paths.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let short = text.strip_prefix(r"\\?\").filter(|rest| rest.as_bytes().get(1) == Some(&b':'));
    short
        .and_then(backend_core::navigation::typed_path)
        .unwrap_or_else(|| backend_core::navigation::typed_path(&text).unwrap_or_else(|| path.to_owned()))
}

#[cfg(test)]
#[path = "../../tests/unit/folders/link.rs"]
mod tests;
