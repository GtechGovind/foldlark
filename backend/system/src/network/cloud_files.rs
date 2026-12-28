//! Files of cloud services such as OneDrive, Dropbox and iCloud: where each one is now, and where it should be.
//!
//! All services that use the cloud files of Windows give the same answers here. Nothing in this file reads a file, so
//! nothing downloads one.

use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::{
            CloudFilters::{
                CF_PIN_STATE_PINNED, CF_PIN_STATE_UNPINNED, CF_SET_PIN_FLAG_NONE, CF_SET_PIN_FLAG_RECURSE,
                CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC, CfGetSyncRootInfoByPath, CfSetPinState,
            },
            EnhancedStorage::PKEY_StorageProviderState,
            FileSystem::{
                FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_PINNED,
                FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_FLAG_BACKUP_SEMANTICS,
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, GetFileAttributesW,
                INVALID_FILE_ATTRIBUTES,
            },
        },
        UI::Shell::{
            IShellItem2, PropertiesSystem::GPS_FASTPROPERTIESONLY, PropertiesSystem::IPropertyStore,
            SHCreateItemFromParsingName,
        },
    },
    core::HSTRING,
};

use crate::{
    folders::{FolderError, long_path},
    operations::com::on_com_thread,
};

/// Where a file of a cloud service is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudState {
    /// Opening it downloads it.
    OnlineOnly,
    /// Here now. The service may take it away when the drive gets full.
    OnThisPc,
    AlwaysKept,
    /// On its way up or down.
    Syncing,
    Failed,
}

/// Where the user wants files to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    OnThisPc,
    /// Frees the space. The service does it once its own copy is complete.
    Online,
}

/// Whether a cloud service keeps `folder` in step.
pub fn is_cloud_folder(folder: &Path) -> bool {
    let mut info = CF_SYNC_ROOT_BASIC_INFO::default();
    // SAFETY: the buffer is passed with its size, and all of it lives until the call returns.
    let found = unsafe {
        CfGetSyncRootInfoByPath(
            &HSTRING::from(folder),
            CF_SYNC_ROOT_INFO_BASIC,
            (&raw mut info).cast(),
            size_of::<CF_SYNC_ROOT_BASIC_INFO>() as u32,
            None,
        )
    };
    found.is_ok()
}

/// Sends the state of each item of a cloud folder by its place in `names`. What is gone meanwhile is left out.
pub fn cloud_states(
    folder: &Path,
    names: &[String],
    stopped: &(dyn Fn() -> bool + Sync),
    on_state: &mut (dyn FnMut(usize, CloudState) + Send),
) -> Result<(), FolderError> {
    let work = || {
        for (at, name) in names.iter().enumerate() {
            if stopped() {
                return;
            }
            if let Some(state) = state(&folder.join(name)) {
                on_state(at, state);
            }
        }
    };
    Ok(on_com_thread(work)?)
}

/// Asks the service to keep a file or a whole folder here, or only online. It works on that by itself afterwards.
pub fn keep(path: &Path, keep: Keep) -> Result<(), FolderError> {
    let state = match keep {
        Keep::OnThisPc => CF_PIN_STATE_PINNED,
        Keep::Online => CF_PIN_STATE_UNPINNED,
    };
    let path = long_path(path)?;
    let flags = attributes(&path).ok_or(FolderError::NotFound)?;
    // Windows would put the mark on an ordinary file too, where it means nothing.
    if !is_cloud_folder(&path) {
        return Err(FolderError::NotFound);
    }
    let is_folder = flags.contains(FILE_ATTRIBUTE_DIRECTORY);
    let flags = if is_folder { CF_SET_PIN_FLAG_RECURSE } else { CF_SET_PIN_FLAG_NONE };
    let file = open(&path)?;
    // SAFETY: the file is open until the call returns.
    unsafe { CfSetPinState(HANDLE(file.as_raw_handle()), state, flags, None) }?;
    Ok(())
}

/// Opened this way, Windows gives the attributes and never the content.
fn open(path: &PathBuf) -> std::io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
}

/// The caller has COM.
fn state(path: &Path) -> Option<CloudState> {
    let flags = attributes(path)?;
    Some(told_by_service(path).unwrap_or_else(|| told_by_attributes(flags)))
}

fn attributes(path: &Path) -> Option<FILE_FLAGS_AND_ATTRIBUTES> {
    // SAFETY: the text lives until the call returns.
    let flags = unsafe { GetFileAttributesW(&HSTRING::from(path)) };
    (flags != INVALID_FILE_ATTRIBUTES).then_some(FILE_FLAGS_AND_ATTRIBUTES(flags))
}

fn told_by_attributes(flags: FILE_FLAGS_AND_ATTRIBUTES) -> CloudState {
    let has = |wanted: FILE_FLAGS_AND_ATTRIBUTES| flags.0 & wanted.0 != 0;
    let is_online = has(FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS);
    match (is_online, has(FILE_ATTRIBUTE_PINNED)) {
        // It should be here and is not yet.
        (true, true) => CloudState::Syncing,
        (true, false) => CloudState::OnlineOnly,
        (false, true) => CloudState::AlwaysKept,
        (false, false) => CloudState::OnThisPc,
    }
}

/// What the column "Status" of File Explorer shows. Only properties that need no look into the file are asked.
fn told_by_service(path: &Path) -> Option<CloudState> {
    // SAFETY: the caller has COM, and all values outlive their calls.
    let state = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let store: IPropertyStore = item.GetPropertyStore(GPS_FASTPROPERTIESONLY).ok()?;
        u32::try_from(&store.GetValue(&PKEY_StorageProviderState).ok()?).ok()?
    };
    of_service(state)
}

/// The numbers that Windows documents as STORAGE_PROVIDER_STATE.
fn of_service(state: u32) -> Option<CloudState> {
    match state {
        1 => Some(CloudState::OnlineOnly),
        2 => Some(CloudState::OnThisPc),
        3 => Some(CloudState::AlwaysKept),
        4..=6 | 10 => Some(CloudState::Syncing),
        7 | 8 => Some(CloudState::Failed),
        // It says nothing, or the file is not kept in step.
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/cloud_files.rs"]
mod tests;
