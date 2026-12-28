//! Checks each step and hands it to Windows' copy engine, which starts only after the last one.

use std::{
    ffi::OsStr,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use backend_core::items::ItemKind;
use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
            MOVE_FILE_FLAGS, MoveFileExW,
        },
        UI::Shell::{IFileOperation, IShellItem},
    },
    core::{HSTRING, PCWSTR},
};

use crate::folders::long_path;

use super::{
    OperationError, Transfer,
    items::{check_name, item_at, item_in},
    listener::{ItemListener, Replacement},
    perform::Step,
    recycle_bin::bin_capacity,
    signals::Gate,
};

/// Looking up a folder by path takes Windows 7 ms, and an item inside a known folder 0.1 ms. So
/// the last one is kept.
type LastFolder = Option<(PathBuf, IShellItem)>;

/// Fills batches for one job.
pub(super) struct Prepare<'a> {
    gate: &'a Gate,
    source: LastFolder,
    target: LastFolder,
}

impl<'a> Prepare<'a> {
    pub fn new(gate: &'a Gate) -> Self {
        Self { gate, source: None, target: None }
    }

    /// Checks one step and gives it to `engine`. False when it is done already.
    pub fn add(
        &mut self,
        engine: &IFileOperation,
        step: Step<'_>,
        mut listener: ItemListener,
    ) -> Result<bool, OperationError> {
        // SAFETY for every engine call below: items, names and listeners live through the call,
        // and the engine counts the ones it keeps.
        match step {
            Step::Copy(transfer) => {
                let name = name_for(transfer, None, &mut listener)?;
                let (item, folder) = (self.source(&transfer.from)?, self.target(&transfer.to)?);
                unsafe { engine.CopyItem(&item, &folder, &name, &listener.into_sink())? };
            }
            Step::Move(transfer) => {
                let name = name_for(transfer, Some(&transfer.from), &mut listener)?;
                if !transfer.replace && move_on_drive(&transfer.from, &transfer.to) {
                    listener.moved(&transfer.to);
                    return Ok(false);
                }
                let (item, folder) = (self.source(&transfer.from)?, self.target(&transfer.to)?);
                unsafe { engine.MoveItem(&item, &folder, &name, &listener.into_sink())? };
            }
            Step::Restore { in_bin, to } => {
                let name = new_name(to)?;
                check_free(to)?;
                let item = self.source(in_bin)?;
                // The only change made here: Windows cannot restore into a folder that is gone.
                fs::create_dir_all(to.parent().ok_or(OperationError::BadName)?)?;
                let folder = self.target(to)?;
                unsafe { engine.MoveItem(&item, &folder, &name, &listener.into_sink())? };
            }
            Step::Rename { item, name } => {
                if Path::new(name).file_name() != Some(name) {
                    return Err(OperationError::BadName);
                }
                let to = item.with_file_name(name);
                let name = new_name(&to)?;
                // Changing only capital letters finds the item itself, which is fine.
                if !same_place(item, &to) {
                    check_free(&to)?;
                }
                if move_on_drive(item, &to) {
                    listener.moved(&to);
                    return Ok(false);
                }
                unsafe { engine.RenameItem(&self.source(item)?, &name, &listener.into_sink())? };
            }
            Step::Create { path, kind } => {
                let name = new_name(path)?;
                check_free(path)?;
                let attributes = match kind {
                    ItemKind::Folder => FILE_ATTRIBUTE_DIRECTORY,
                    ItemKind::File => FILE_ATTRIBUTE_NORMAL,
                };
                let folder = self.target(path)?;
                unsafe { engine.NewItem(&folder, attributes.0, &name, PCWSTR::null(), &listener.into_sink())? };
            }
            Step::Recycle { item } => {
                let room = bin_capacity(item).ok_or(OperationError::NoRecycleBin)?;
                // Windows does not always notice this itself, and then deletes for good.
                if self.total_size(item)? >= room {
                    return Err(OperationError::NoRecycleBin);
                }
                unsafe { engine.DeleteItem(&self.source(item)?, &listener.into_sink())? };
            }
            Step::Delete { item } => unsafe { engine.DeleteItem(&self.source(item)?, &listener.into_sink())? },
        }
        Ok(true)
    }

    /// The bytes in a file, or in everything inside a folder.
    fn total_size(&self, item: &Path) -> Result<u64, OperationError> {
        let info = fs::symlink_metadata(item)?;
        let mut size = if info.is_dir() { 0 } else { info.len() };
        let mut folders = if info.is_dir() { vec![item.to_path_buf()] } else { Vec::new() };
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder)? {
                if self.gate.is_stopped() {
                    return Err(OperationError::Cancelled);
                }
                let entry = entry?;
                // Links count as nothing here, and are not followed.
                let info = entry.metadata()?;
                if info.is_dir() {
                    folders.push(entry.path());
                } else {
                    size += info.len();
                }
            }
        }
        Ok(size)
    }

    fn source(&mut self, item: &Path) -> Result<IShellItem, OperationError> {
        // A whole drive has no name here, so it can never be moved or deleted.
        let name = item.file_name().ok_or(OperationError::BadName)?;
        check_name(name)?;
        Ok(item_in(&parent_item(&mut self.source, item)?, name)?)
    }

    fn target(&mut self, to: &Path) -> Result<IShellItem, OperationError> {
        parent_item(&mut self.target, to)
    }
}

/// Moves within one drive by changing only the path: at once, never half done, never replacing.
///
/// Windows' copy engine also updates the Quick Access list for every folder it moves, and waits
/// without end when another program holds that list. False means that nothing was changed.
fn move_on_drive(from: &Path, to: &Path) -> bool {
    // Windows marks special folders such as Documents this way, and must hear itself that they move.
    let special = FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0;
    if !fs::symlink_metadata(from).is_ok_and(|item| !item.is_dir() || item.file_attributes() & special == 0) {
        return false;
    }
    let (Ok(from), Ok(to)) = (long_path(from), long_path(to)) else { return false };
    // SAFETY: both texts live until the call returns. Without flags it fails for another drive or a taken name.
    unsafe { MoveFileExW(&HSTRING::from(from.as_path()), &HSTRING::from(to.as_path()), MOVE_FILE_FLAGS(0)) }.is_ok()
}

/// Gives the name Windows should write to.
///
/// A file that replaces another gets a temporary name first. Windows would remove the old file
/// at the start, and it would be gone after a cancel or on a full disk.
fn name_for(
    transfer: &Transfer,
    give_back: Option<&Path>,
    listener: &mut ItemListener,
) -> Result<HSTRING, OperationError> {
    /// Jobs run side by side, so the place in the list alone could be the same twice.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if !check_transfer(transfer)? {
        return new_name(&transfer.to);
    }
    listener.replaces = Some(Replacement { to: transfer.to.clone(), give_back: give_back.map(Path::to_path_buf) });
    // When a killed job left one behind, Windows picks another name and tells us.
    Ok(HSTRING::from(format!("~{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
}

/// Refuses what would lose data. True when a file there will be replaced.
pub(super) fn check_transfer(Transfer { from, to, replace }: &Transfer) -> Result<bool, OperationError> {
    new_name(to)?;
    let source = fs::symlink_metadata(from)?;
    let folder = to.parent().ok_or(OperationError::BadName)?;
    // Links are only a name, so they cannot contain their target.
    if source.is_dir() && fs::canonicalize(folder)?.starts_with(fs::canonicalize(from)?) {
        return Err(OperationError::IntoItself);
    }
    if !replace || source.is_dir() {
        check_free(to)?;
        return Ok(false);
    }
    if same_place(from, to) {
        return Err(OperationError::IntoItself);
    }
    match fs::symlink_metadata(to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Ok(old) if !old.is_dir() => Ok(true),
        Ok(_) => Err(OperationError::AlreadyExists),
        Err(error) => Err(error.into()),
    }
}

/// The folder `path` is in.
fn parent_item(last: &mut LastFolder, path: &Path) -> Result<IShellItem, OperationError> {
    let folder = path.parent().ok_or(OperationError::BadName)?;
    match last {
        Some((known, item)) if known == folder => Ok(item.clone()),
        _ => Ok(last.insert((folder.to_path_buf(), item_at(folder)?)).1.clone()),
    }
}

fn new_name(path: &Path) -> Result<HSTRING, OperationError> {
    let name: &OsStr = path.file_name().ok_or(OperationError::BadName)?;
    check_name(name)?;
    Ok(HSTRING::from(name))
}

/// Fails when something has this name, also when it is a link to nowhere.
fn check_free(path: &Path) -> Result<(), OperationError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(OperationError::AlreadyExists),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// True when both paths lead to one item, whatever their capital letters.
fn same_place(one: &Path, other: &Path) -> bool {
    matches!((fs::canonicalize(one), fs::canonicalize(other)), (Ok(one), Ok(other)) if one == other)
}
