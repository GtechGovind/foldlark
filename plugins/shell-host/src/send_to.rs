//! The places of "Send to": what is in that folder of Windows. Sending is the same as dropping files there.

use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use backend_system::operations::take_text;
use plugin_api::shell::{Image, Place, Target};
use windows::{
    Win32::{
        Foundation::{POINTL, SIZE},
        Graphics::Gdi::DeleteObject,
        Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN,
        System::{
            Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget},
            SystemServices::MK_LBUTTON,
        },
        UI::Shell::{
            BHID_SFUIObject, FOLDERID_SendTo, IShellItem, IShellItemImageFactory, KF_FLAG_DEFAULT,
            SHCreateItemFromIDList, SHGetKnownFolderPath, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
        },
    },
    core::{Interface, Result},
};

use crate::{
    files::{Files, Name},
    pictures::{ICON, from_menu},
    windows_of_others::wait_until_closed,
};

const MOST_PLACES: usize = 50;

pub fn places() -> std::result::Result<Vec<Place>, &'static str> {
    // SAFETY: a plain question. `take_text` frees the answer.
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_SendTo, KF_FLAG_DEFAULT, None) }.map_err(|_| "not_found")?;
    in_folder(Path::new(&take_text(folder)))
}

/// Everything in `folder` that is not hidden, by name.
fn in_folder(folder: &Path) -> std::result::Result<Vec<Place>, &'static str> {
    let entries = fs::read_dir(folder).map_err(|_| "not_found")?.flatten();
    let shown = entries
        .filter(|entry| entry.metadata().is_ok_and(|details| details.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 == 0));
    let mut places: Vec<_> = shown.take(MOST_PLACES).filter_map(|entry| place(entry.path())).collect();
    places.sort_by_cached_key(|place| place.name.to_lowercase());
    Ok(places)
}

fn place(path: PathBuf) -> Option<Place> {
    let item = item(&path).ok()?;
    // SAFETY: the item is alive, and `take_text` frees the text.
    let name = take_text(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok()?).to_string_lossy().into_owned();
    Some(Place { name, icon: icon(&item), path })
}

fn icon(item: &IShellItem) -> Option<Image> {
    let side = ICON as i32;
    // SAFETY: the item is alive. The picture is ours and is freed after it was copied.
    unsafe {
        let picture = item.cast::<IShellItemImageFactory>().ok()?;
        let picture = picture.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY).ok()?;
        let image = from_menu(picture);
        let _ = DeleteObject(picture.into());
        image
    }
}

fn item(path: &Path) -> Result<IShellItem> {
    let name = Name::of(path)?;
    // SAFETY: the name lives through the call.
    unsafe { SHCreateItemFromIDList(name.as_ptr()) }
}

/// Drops `files` onto `to`. They are copied or linked, never moved away.
pub fn send(files: &[PathBuf], to: &Path) -> std::result::Result<(), &'static str> {
    let folder = files.first().and_then(|file| file.parent()).ok_or("not_found")?.to_path_buf();
    let files = Files::of(&Target { folder, items: files.to_vec() }).map_err(|_| "not_found")?;
    let effect = drop_on(&files, to, DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0))
        .map_err(|error| crate::reason(&error))?;
    if effect == DROPEFFECT_NONE {
        return Err("not_taken");
    }
    wait_until_closed();
    Ok(())
}

/// Does what letting go of the files over `to` does. The answer is what happened to them.
pub fn drop_on(files: &Files, to: &Path, allowed: DROPEFFECT) -> Result<DROPEFFECT> {
    let at = POINTL::default();
    let mut effect = allowed;
    // SAFETY: all objects live through the calls, and `effect` outlives them.
    unsafe {
        let target: IDropTarget = item(to)?.BindToHandler(None, &BHID_SFUIObject)?;
        let data = files.data()?;
        target.DragEnter(data.as_ref(), MK_LBUTTON, at, &mut effect)?;
        if effect == DROPEFFECT_NONE {
            target.DragLeave()?;
            return Ok(effect);
        }
        // The target chooses again among everything that is allowed.
        effect = allowed;
        target.Drop(data.as_ref(), MK_LBUTTON, at, &mut effect)?;
    }
    Ok(effect)
}

#[cfg(test)]
#[path = "../tests/unit/send_to.rs"]
mod tests;
