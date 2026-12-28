//! The folders that a library of Windows shows together. A library is a file that ends in `.library-ms`.

use std::path::Path;

use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STGM_READ, STGM_READWRITE},
        UI::Shell::{
            DSFT_DETECT, IShellItem, IShellItemArray, IShellLibrary, LFF_ALLITEMS, SIGDN_DESKTOPABSOLUTEPARSING,
            ShellLibrary,
        },
    },
    core::Result,
};

use crate::operations::{OperationError, change_safely, item_at, on_com_thread, take_text};

/// The folders, one in each line. New files go to the first.
pub(crate) fn library_folders(library: &Path) -> std::result::Result<Option<String>, OperationError> {
    Ok(on_com_thread(|| -> Result<Option<String>> {
        let mut paths = Vec::new();
        for folder in folders(&open(library, false)?)? {
            // SAFETY: the text belongs to us and is freed by `take_text`.
            paths.push(
                take_text(unsafe { folder.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }?)
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        Ok((!paths.is_empty()).then(|| paths.join("\n")))
    })??)
}

/// Gives the library other folders. All of them must be there.
pub(crate) fn set_library_folders(library: &Path, wanted: Option<&str>) -> std::result::Result<(), OperationError> {
    let wanted: Vec<_> = wanted.unwrap_or_default().lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if wanted.is_empty() {
        return Err(OperationError::NotKept);
    }
    change_safely(library, &|copy| {
        Ok(on_com_thread(|| -> Result<()> {
            let items = wanted.iter().map(|path| item_at(Path::new(path))).collect::<Result<Vec<_>>>()?;
            let library = open(copy, true)?;
            for old in folders(&library)? {
                // SAFETY: both are counted objects of this thread.
                unsafe { library.RemoveFolder(&old) }?;
            }
            for item in &items {
                // SAFETY: as above.
                unsafe { library.AddFolder(item) }?;
            }
            // SAFETY: as above. The last call writes the file.
            unsafe {
                library.SetDefaultSaveFolder(DSFT_DETECT, &items[0])?;
                library.Commit()
            }
        })??)
    })
}

fn open(library: &Path, to_change: bool) -> Result<IShellLibrary> {
    let mode = if to_change { STGM_READWRITE } else { STGM_READ };
    // SAFETY: COM is ready on this thread, and the item lives through the call.
    unsafe {
        let open: IShellLibrary = CoCreateInstance(&ShellLibrary, None, CLSCTX_INPROC_SERVER)?;
        open.LoadLibraryFromItem(&item_at(library)?, mode.0)?;
        Ok(open)
    }
}

fn folders(library: &IShellLibrary) -> Result<Vec<IShellItem>> {
    // SAFETY: counted objects of this thread, and the numbers are below the count.
    unsafe {
        let all: IShellItemArray = library.GetFolders(LFF_ALLITEMS)?;
        (0..all.GetCount()?).map(|at| all.GetItemAt(at)).collect()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/library.rs"]
mod tests;
