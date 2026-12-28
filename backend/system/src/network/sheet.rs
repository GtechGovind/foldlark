//! Windows' own share window. It sends to other PCs with nothing installed there, and to apps on this PC.

use std::{cell::RefCell, path::PathBuf};

use windows::{
    ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager},
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile, StorageFolder},
    Win32::{UI::Input::KeyboardAndMouse::GetActiveWindow, UI::Shell::IDataTransferManagerInterop},
    core::{AgileReference, HSTRING, Interface, Result, factory},
};
use windows_collections::IIterable;

use crate::shell::ShellError;

/// Files that Windows has looked at and can share.
#[derive(Clone)]
pub struct Shareable {
    /// Made on one thread and given to Windows on another.
    items: Vec<AgileReference<IStorageItem>>,
    title: String,
}

impl Shareable {
    /// Takes a moment for each file, so never on the window's thread. `title` is what the window shows.
    pub fn new(items: &[PathBuf], title: String) -> std::result::Result<Self, ShellError> {
        let items = items.iter().map(|item| {
            let path = HSTRING::from(item.as_path());
            let item: IStorageItem = if item.is_dir() {
                StorageFolder::GetFolderFromPathAsync(&path)?.join()?.cast()?
            } else {
                StorageFile::GetFileFromPathAsync(&path)?.join()?.cast()?
            };
            AgileReference::new(&item)
        });
        Ok(Self { items: items.collect::<Result<_>>()?, title })
    }
}

thread_local! {
    /// What we told Windows for the last time, so that it can be taken back.
    static LAST: RefCell<Option<(DataTransferManager, i64)>> = const { RefCell::new(None) };
}

/// Shows the share window over the active window. Windows needs this on the window's thread, and it returns at once.
pub fn show_sheet(files: Shareable) -> std::result::Result<(), ShellError> {
    // SAFETY: it only asks.
    let window = unsafe { GetActiveWindow() };
    if window.is_invalid() {
        return Err(ShellError::Failed);
    }
    let windows = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: the window belongs to this thread and is open.
    let manager: DataTransferManager = unsafe { windows.GetForWindow(window) }?;
    if let Some((manager, token)) = LAST.take() {
        // An error means that its window is gone.
        let _ = manager.RemoveDataRequested(token);
    }
    let give = move |_: windows::core::Ref<DataTransferManager>, asked: windows::core::Ref<DataRequestedEventArgs>| {
        let data = asked.ok()?.Request()?.Data()?;
        data.Properties()?.SetTitle(&HSTRING::from(&files.title))?;
        let items = files.items.iter().map(|item| item.resolve().map(Some)).collect::<Result<Vec<_>>>()?;
        data.SetStorageItemsReadOnly(&IIterable::from(items))
    };
    let token = manager.DataRequested(&TypedEventHandler::new(give))?;
    LAST.set(Some((manager, token)));
    // SAFETY: as above.
    Ok(unsafe { windows.ShowShareUIForWindow(window) }?)
}

#[cfg(test)]
#[path = "../../tests/unit/network/sheet.rs"]
mod tests;
