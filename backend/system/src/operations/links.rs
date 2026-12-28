//! Makes one file or folder reachable from a second place.

use std::{
    fs,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    operations::LinkKind,
};
use windows::{
    Win32::{
        Foundation::{ERROR_PRIVILEGE_NOT_HELD, HANDLE, MAX_PATH},
        Storage::FileSystem::{
            CreateSymbolicLinkW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE, SYMBOLIC_LINK_FLAG_DIRECTORY, SYMBOLIC_LINK_FLAGS,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
            IO::DeviceIoControl,
            Ioctl::FSCTL_SET_REPARSE_POINT,
            SystemServices::{FILE_SUPPORTS_HARD_LINKS, FILE_SUPPORTS_REPARSE_POINTS, IO_REPARSE_TAG_MOUNT_POINT},
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};

use super::{
    OperationError,
    com::on_com_thread,
    fast_file::{at_free_name, put_at},
    items::shell_path,
};
use crate::{
    drives::{Speed, work_drive},
    folders::long_path,
};

/// Why a kind of link cannot be made here. `None` means it can.
pub type Refused = Option<&'static str>;

/// Which kinds of link to `items` can be made in `folder`. The reasons are short codes.
///
/// Symbolic links need a right that most users do not have. Whether we have it is known from trying it in `probe`,
/// a folder of our own.
pub fn link_kinds(items: &[ItemPath], folder: &Path, probe: &Path) -> [(LinkKind, Refused); 4] {
    let is_folder = |item: &ItemPath| long_path(item).is_ok_and(|item| item.is_dir());
    let (folders, all) = (items.iter().filter(|item| is_folder(item)).count(), items.len());
    let there = work_drive(folder);
    let can = |flag: u32| there.as_ref().is_some_and(|drive| drive.can & flag != 0);
    let is_same_drive = there.is_some()
        && items
            .iter()
            .all(|item| work_drive(item).map(|drive| drive.root) == there.as_ref().map(|drive| drive.root.clone()));
    LinkKind::ALL.map(|kind| {
        let refused = match kind {
            LinkKind::Shortcut => None,
            _ if !can(FILE_SUPPORTS_REPARSE_POINTS) && kind != LinkKind::Hard => Some("drive_cannot"),
            LinkKind::Symbolic => (!may_make_symbolic(probe)).then_some("needs_rights"),
            LinkKind::Junction if folders < all => Some("only_folders"),
            LinkKind::Junction => items.iter().any(|item| is_remote(item)).then_some("only_this_pc"),
            LinkKind::Hard if folders > 0 => Some("only_files"),
            LinkKind::Hard if !is_same_drive => Some("same_drive"),
            LinkKind::Hard => (!can(FILE_SUPPORTS_HARD_LINKS)).then_some("drive_cannot"),
        };
        (kind, refused)
    })
}

/// Makes a link at `at` that leads to `item`. Never replaces: a taken name gets a number. Returns where it is.
pub fn link(item: &Path, at: &Path, kind: LinkKind) -> Result<ItemPath, OperationError> {
    let job = Job::start(events::OPERATION_RUN);
    let made = make(item, at, kind);
    match &made {
        Ok(_) => job.done(Some(1)),
        Err(reason) => job.failed(reason.code()),
    }
    made
}

fn make(item: &Path, at: &Path, kind: LinkKind) -> Result<ItemPath, OperationError> {
    let (from, to) = (long(item)?, long(at)?);
    let named = |place: PathBuf| place.file_name().map_or_else(|| at.to_owned(), |name| at.with_file_name(name));
    if kind == LinkKind::Hard {
        // One step. Two names of one file can be renamed onto each other, so no other name is used on the way.
        let put = |place: &Path| fs::hard_link(&from, place).map_err(OperationError::from);
        return at_free_name(&to, ItemKind::File, put).map(named);
    }
    // It is complete before it gets its name, like every other new file.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    // Windows wants this ending for a shortcut.
    let partial = to.with_file_name(format!("~{}-{number}.lnk", std::process::id()));
    let made = match kind {
        LinkKind::Shortcut => shortcut(item, &partial),
        LinkKind::Junction => junction(item, &partial),
        LinkKind::Symbolic | LinkKind::Hard => symbolic(item, from.is_dir(), &partial),
    };
    let placed = made.and_then(|()| {
        let is_folder = fs::symlink_metadata(&partial)?.file_attributes() & 0x10 != 0;
        put_at(&partial, &to, if is_folder { ItemKind::Folder } else { ItemKind::File })
    });
    match placed {
        Ok(place) => Ok(named(place)),
        Err(reason) => {
            // Mostly it was never made. Neither of these can touch what the link leads to.
            let _ = fs::remove_file(&partial).or_else(|_| fs::remove_dir(&partial));
            Err(reason)
        }
    }
}

fn long(path: &Path) -> Result<PathBuf, OperationError> {
    long_path(path).map_err(|_| OperationError::BadName)
}

fn shortcut(item: &Path, at: &Path) -> Result<(), OperationError> {
    let target = shell_path(item)?;
    // A shortcut would lead to a shorter path without a word.
    if target.as_os_str().encode_wide().count() >= MAX_PATH as usize {
        return Err(OperationError::PathTooLong);
    }
    let target = HSTRING::from(target.as_path());
    let folder = HSTRING::from(item.parent().map(shell_path).transpose()?.unwrap_or_default().as_path());
    let place = HSTRING::from(shell_path(at)?.as_path());
    let write = || -> windows::core::Result<()> {
        // SAFETY: COM is ready on this thread, and all texts live until the calls return.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&target)?;
            link.SetWorkingDirectory(&folder)?;
            link.cast::<IPersistFile>()?.Save(&place, true)
        }
    };
    Ok(on_com_thread(write)??)
}

fn symbolic(item: &Path, is_folder: bool, at: &Path) -> Result<(), OperationError> {
    let folder = if is_folder { SYMBOLIC_LINK_FLAG_DIRECTORY } else { SYMBOLIC_LINK_FLAGS(0) };
    let flags = SYMBOLIC_LINK_FLAGS(folder.0 | SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE.0);
    let (at, target) = (HSTRING::from(at), HSTRING::from(shell_path(item)?.as_path()));
    // SAFETY: both texts live until the call returns.
    if unsafe { CreateSymbolicLinkW(&at, &target, flags) } {
        return Ok(());
    }
    let error = windows::core::Error::from_thread();
    let is_forbidden = error.code() == ERROR_PRIVILEGE_NOT_HELD.to_hresult();
    Err(if is_forbidden { OperationError::AccessDenied } else { error.into() })
}

/// Windows decides by a right and by the developer mode. Trying is the only sure way to know.
fn may_make_symbolic(probe: &Path) -> bool {
    let at = probe.join(format!("~{}.link", std::process::id()));
    let made = symbolic(probe, true, &at).is_ok();
    if made {
        let _ = fs::remove_dir(at);
    }
    made
}

fn is_remote(item: &Path) -> bool {
    work_drive(item).is_none_or(|drive| drive.speed == Speed::Far)
}

/// A folder that Windows sends on to `item`.
fn junction(item: &Path, at: &Path) -> Result<(), OperationError> {
    let target = shell_path(item)?;
    let text = |path: &str| -> Vec<u8> { path.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let shown: Vec<u8> = target.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
    let real = [text(r"\??\"), shown.clone()].concat();
    let end = [0_u8; 2];
    // Where both texts start and how long they are, then the texts.
    let numbers = [0, real.len(), real.len() + 2, shown.len()];
    let mut data = Vec::new();
    for number in numbers {
        data.extend(u16::try_from(number).map_err(|_| OperationError::PathTooLong)?.to_le_bytes());
    }
    data.extend([real.as_slice(), &end, &shown, &end].concat());
    let length = u16::try_from(data.len()).map_err(|_| OperationError::PathTooLong)?;
    let whole = [&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes()[..], &length.to_le_bytes(), &end, &data].concat();

    fs::create_dir(at)?;
    let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
    let folder = fs::File::options().write(true).custom_flags(flags).open(at)?;
    let mut written = 0;
    // SAFETY: the folder is open for writing, and the data with its size lives until the call returns.
    unsafe {
        DeviceIoControl(
            HANDLE(folder.as_raw_handle()),
            FSCTL_SET_REPARSE_POINT,
            Some(whole.as_ptr().cast()),
            whole.len() as u32,
            None,
            0,
            Some(&raw mut written),
            None,
        )
    }?;
    Ok(())
}

/// Makes a file with this content at `path`, or with a number when that is taken. Returns where it is.
pub fn save(path: &Path, content: &[u8]) -> Result<ItemPath, OperationError> {
    let job = Job::start(events::OPERATION_RUN);
    let write = || -> Result<ItemPath, OperationError> {
        let to = long(path)?;
        let partial = to.with_file_name(format!("~{}.new", std::process::id()));
        let place = fs::write(&partial, content)
            .map_err(OperationError::from)
            .and_then(|()| put_at(&partial, &to, ItemKind::File))
            .inspect_err(|_| _ = fs::remove_file(&partial))?;
        Ok(place.file_name().map_or_else(|| path.to_owned(), |name| path.with_file_name(name)))
    };
    let saved = write();
    match &saved {
        Ok(_) => job.done(Some(1)),
        Err(reason) => job.failed(reason.code()),
    }
    saved
}

#[cfg(test)]
#[path = "../../tests/unit/operations/links.rs"]
mod tests;
