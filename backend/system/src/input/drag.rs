//! Drags files out of our window into any other app.

use std::{path::PathBuf, sync::mpsc, thread, time::Duration};

use backend_core::logs::{Job, events};
use windows::{
    Win32::{
        Foundation::POINT,
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource, ReleaseStgMedium,
            },
        },
        UI::Input::KeyboardAndMouse::GetCapture,
        UI::Shell::{
            BHID_DataObject, CFSTR_LOGICALPERFORMEDDROPEFFECT, CFSTR_PERFORMEDDROPEFFECT, Common::ITEMIDLIST, ILFree,
            SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHGetIDListFromObject,
        },
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, WindowFromPoint},
    },
    core::{PCWSTR, Result},
};

use super::formats::{file_list, format_number, read_effect, shared_memory};
use crate::operations::{item_at, on_com_thread};

/// Windows needs a moment for each file, on the disk. A slow network folder must not hold the
/// window, so after this time the drag starts with the plain list of paths, which all apps read.
const LOOK_UP_LIMIT: Duration = Duration::from_millis(100);
const MOST_LOOKED_UP: usize = 500;

/// What the user did with files dragged out of our window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dragged {
    /// The other app needs nothing more: it has a copy, or it moved the files itself.
    Copied,
    /// The other app took a copy and wants the originals gone. They are still there.
    WantsMove,
    Linked,
    /// The user cancelled, or let go where nothing takes files.
    Nothing,
}

/// Drags `files` until the user lets go. The originals are never removed here.
///
/// Call it on the window's thread while the mouse button is down. It returns when the drag is
/// over, and the window keeps working meanwhile.
pub fn drag_out(files: &[PathBuf]) -> Dragged {
    if files.is_empty() {
        return Dragged::Nothing;
    }
    let job = Job::start(events::DRAG_DROP);
    let allowed = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let dropped = data_object(files).and_then(|data| {
        // SAFETY: the window library started OLE on this thread, and `data` lives through the call.
        // Without a source of our own, Windows adds its usual one with the picture at the pointer.
        let effect = unsafe { SHDoDragDrop(None, &data, None::<&IDropSource>, allowed) }?;
        let said = |name| read_said(&data, name);
        Ok(meaning(effect, said(CFSTR_PERFORMEDDROPEFFECT), said(CFSTR_LOGICALPERFORMEDDROPEFFECT)))
    });
    match dropped {
        // Dropping the job without an ending logs it as cancelled.
        Ok(Dragged::Nothing) => Dragged::Nothing,
        Ok(dragged) => {
            job.done(Some(files.len() as u64));
            dragged
        }
        Err(_) => {
            job.failed("failed");
            Dragged::Nothing
        }
    }
}

/// Whether the pointer is over the window that the mouse button was pressed in, and not over another one in
/// front of it. Call it on the window's thread while the button is down.
pub fn is_over_own_window() -> bool {
    let mut at = POINT::default();
    // SAFETY: plain questions to Windows, and `at` lives through the call.
    unsafe {
        let own = GetCapture();
        GetCursorPos(&mut at).is_ok()
            && !own.is_invalid()
            && GetAncestor(WindowFromPoint(at), GA_ROOT) == GetAncestor(own, GA_ROOT)
    }
}

/// What happened, from the drop's result and what the other app wrote into the data afterwards.
fn meaning(effect: DROPEFFECT, performed: Option<DROPEFFECT>, logical: Option<DROPEFFECT>) -> Dragged {
    if effect.contains(DROPEFFECT_MOVE) {
        // Only an app that says so twice has made its copy. In doubt the originals stay.
        return if performed == Some(DROPEFFECT_MOVE) { Dragged::WantsMove } else { Dragged::Copied };
    }
    if effect.contains(DROPEFFECT_LINK) {
        return Dragged::Linked;
    }
    // File Explorer moves by itself, and then answers "nothing" so that nobody deletes twice.
    let moved_itself = logical == Some(DROPEFFECT_MOVE);
    if effect.contains(DROPEFFECT_COPY) || moved_itself { Dragged::Copied } else { Dragged::Nothing }
}

/// The files in every form another app may ask for.
fn data_object(files: &[PathBuf]) -> Result<IDataObject> {
    let known = look_up(files);
    // SAFETY: the lists live through the calls, and the object keeps what it needs.
    unsafe {
        if !known.is_empty() {
            let lists: Vec<_> = known.iter().map(|item| item.0.cast_const()).collect();
            let object = SHCreateShellItemArrayFromIDLists(&lists)
                .and_then(|items| items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject));
            if object.is_ok() {
                return object;
            }
        }
        let object: IDataObject = SHCreateDataObject(None, None, None::<&IDataObject>)?;
        let memory = shared_memory(&file_list(files)?)?;
        let medium =
            STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: *memory }, ..Default::default() };
        object.SetData(&in_memory(CF_HDROP.0), &medium, true)?;
        // The object frees it from now on.
        std::mem::forget(memory);
        Ok(object)
    }
}

/// Windows' own name for each file. Empty unless all were found in time.
fn look_up(files: &[PathBuf]) -> Vec<ItemList> {
    if files.len() > MOST_LOOKED_UP {
        return Vec::new();
    }
    let (sender, found) = mpsc::channel();
    let files = files.to_vec();
    // Not waited for when it is slow. It touches nothing of ours and ends by itself.
    let started = thread::Builder::new().name("drag".into()).spawn(move || {
        let lists = on_com_thread(|| files.iter().map(|file| ItemList::of(file)).collect::<Result<Vec<_>>>());
        // Nobody listens any more when it took too long.
        let _ = sender.send(lists.ok().and_then(Result::ok).unwrap_or_default());
    });
    if started.is_err() {
        return Vec::new();
    }
    found.recv_timeout(LOOK_UP_LIMIT).unwrap_or_default()
}

/// Plain memory that names one file for Windows. Freed when dropped.
struct ItemList(*mut ITEMIDLIST);

// SAFETY: it is memory without ties to a thread, and only one owner has it.
unsafe impl Send for ItemList {}

impl ItemList {
    fn of(file: &std::path::Path) -> Result<Self> {
        // SAFETY: the item is alive, and the list Windows returns is ours to free.
        unsafe { SHGetIDListFromObject(&item_at(file)?) }.map(Self)
    }
}

impl Drop for ItemList {
    fn drop(&mut self) {
        // SAFETY: Windows made the list for us, and this is its only owner.
        unsafe { ILFree(Some(self.0)) };
    }
}

/// Reads one of the short answers that the other app leaves in the data.
fn read_said(data: &IDataObject, name: PCWSTR) -> Option<DROPEFFECT> {
    let format = in_memory(format_number(name).ok()?);
    // SAFETY: the object is alive. The answer is memory because we asked for that, and it is freed
    // after it was read.
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let effect = read_effect(medium.u.hGlobal);
        ReleaseStgMedium(&mut medium);
        effect
    }
}

fn in_memory(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/input/drag.rs"]
mod tests;
