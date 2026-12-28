//! What a plain copy loses: the date of creation, who may use the file, and the gaps in files that are mostly empty.

use std::{
    fs::{self, File},
    io::{Seek, SeekFrom, Write},
    os::windows::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};

use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, HANDLE},
        Security::{
            DACL_SECURITY_INFORMATION, GetFileSecurityW, GetSecurityDescriptorControl, PSECURITY_DESCRIPTOR,
            SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED, SetFileSecurityW, SetSecurityDescriptorControl,
        },
        Storage::FileSystem::{
            FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_WRITE_ATTRIBUTES, FileBasicInfo, SetFileInformationByHandle,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{FILE_ALLOCATED_RANGE_BUFFER, FSCTL_QUERY_ALLOCATED_RANGES, FSCTL_SET_SPARSE},
            SystemServices::{FILE_PERSISTENT_ACLS, FILE_SUPPORTS_SPARSE_FILES},
        },
    },
    core::HSTRING,
};

use super::{
    OperationError,
    partial::{Look, SHARE_ALL, set_dates},
    signals::Gate,
    streams::{copy_streams, drive_can, has_streams},
};

const PIECE: usize = 1 << 20;
/// Parts with content that Windows names at a time.
const PARTS: usize = 64;

/// Gives a finished copy the dates in `data`, and with `rights` also who may use the original.
pub(super) fn keep(from: &Path, copy: &Path, data: &fs::Metadata, rights: bool) -> Result<(), OperationError> {
    let open = |path: &Path, access: u32| {
        let flags = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;
        File::options().access_mode(access).share_mode(SHARE_ALL).custom_flags(flags).open(path)
    };
    let target = open(copy, FILE_WRITE_ATTRIBUTES.0 | FILE_READ_ATTRIBUTES.0)?;
    let info = FILE_BASIC_INFO {
        CreationTime: data.creation_time().cast_signed(),
        LastAccessTime: data.last_access_time().cast_signed(),
        LastWriteTime: data.last_write_time().cast_signed(),
        // Zero leaves them as they are.
        ..Default::default()
    };
    // SAFETY: the file is open for writing its dates, and the size given is the one of `info`.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(target.as_raw_handle()),
            FileBasicInfo,
            std::ptr::from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )?;
    }
    // From a drive without permissions, everyone would get all of them.
    if rights
        && drive_can(&target, FILE_PERSISTENT_ACLS)
        && drive_can(&open(from, FILE_READ_ATTRIBUTES.0)?, FILE_PERSISTENT_ACLS)
    {
        copy_rights(from, copy)?;
    }
    Ok(())
}

fn copy_rights(from: &Path, to: &Path) -> Result<(), OperationError> {
    let (from, to) = (HSTRING::from(from), HSTRING::from(to));
    let mut size = 0;
    // SAFETY: it only tells the size, and writes nothing without room.
    let _ = unsafe { GetFileSecurityW(&from, DACL_SECURITY_INFORMATION.0, None, 0, &raw mut size) };
    // Numbers of eight bytes, because Windows wants it to begin at such a place.
    let mut room = vec![0_u64; (size as usize).div_ceil(8)];
    let rights = PSECURITY_DESCRIPTOR(room.as_mut_ptr().cast());
    // SAFETY: `room` has the size that Windows asked for and lives until the last call returns, like both texts.
    unsafe {
        GetFileSecurityW(&from, DACL_SECURITY_INFORMATION.0, Some(rights), size, &raw mut size).ok()?;
        let (mut control, mut revision) = (0, 0);
        GetSecurityDescriptorControl(rights, &raw mut control, &raw mut revision)?;
        if control & SE_DACL_AUTO_INHERITED.0 != 0 {
            // Otherwise the copy forgets which permissions came from the folder above.
            SetSecurityDescriptorControl(rights, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERIT_REQ)?;
        }
        SetFileSecurityW(&to, DACL_SECURITY_INFORMATION, rights).ok()?;
    }
    Ok(())
}

/// Copies only the parts with content, so a disk image of 1 TB takes no more room than before.
/// `None` when the drive cannot hold gaps, and then nothing was done.
pub(super) fn copy_with_gaps(
    from: &Path,
    partial: &Path,
    gate: &Gate,
    moved: &dyn Fn(i64),
) -> Result<Option<()>, OperationError> {
    let source = File::options().read(true).share_mode(SHARE_ALL).open(from)?;
    let data = source.metadata()?;
    let mut target = File::options().read(true).write(true).create(true).truncate(true).open(partial)?;
    if !drive_can(&target, FILE_SUPPORTS_SPARSE_FILES) {
        return Ok(None);
    }
    // SAFETY: the file is open for writing, and there is nothing to give or get.
    unsafe {
        DeviceIoControl(HANDLE(target.as_raw_handle()), FSCTL_SET_SPARSE, None, 0, None, 0, None, None)?;
    }
    target.set_len(data.len())?;
    let mut piece = vec![0; PIECE];
    let mut at = 0;
    while at < data.len() {
        let (parts, more) = parts_with_content(&source, at, data.len())?;
        for (start, end) in &parts {
            moved(start.saturating_sub(at) as i64);
            at = *start;
            target.seek(SeekFrom::Start(at))?;
            while at < *end {
                if !gate.pass() {
                    return Err(OperationError::Cancelled);
                }
                let wanted = PIECE.min(usize::try_from(end - at).unwrap_or(PIECE));
                let length = source.seek_read(&mut piece[..wanted], at)?;
                if length == 0 {
                    return Err(OperationError::InUse);
                }
                target.write_all(&piece[..length])?;
                at += length as u64;
                moved(length as i64);
            }
        }
        if !more || parts.is_empty() {
            moved(data.len().saturating_sub(at) as i64);
            break;
        }
    }
    if Look::of(&fs::metadata(from)?) != Look::of(&data) {
        return Err(OperationError::InUse);
    }
    if has_streams(&target) {
        copy_streams(&source, &target)?;
    }
    set_dates(&target, &data)?;
    Ok(Some(()))
}

/// The first parts from `at` on that are not a gap, and whether there may be more.
fn parts_with_content(source: &File, at: u64, size: u64) -> Result<(Vec<(u64, u64)>, bool), OperationError> {
    let wanted = FILE_ALLOCATED_RANGE_BUFFER { FileOffset: at.cast_signed(), Length: (size - at).cast_signed() };
    let mut parts = [FILE_ALLOCATED_RANGE_BUFFER::default(); PARTS];
    let mut bytes = 0;
    // SAFETY: the file is open, and both sizes are the ones of what is given.
    let answer = unsafe {
        DeviceIoControl(
            HANDLE(source.as_raw_handle()),
            FSCTL_QUERY_ALLOCATED_RANGES,
            Some(std::ptr::from_ref(&wanted).cast()),
            size_of_val(&wanted) as u32,
            Some(parts.as_mut_ptr().cast()),
            size_of_val(&parts) as u32,
            Some(&raw mut bytes),
            None,
        )
    };
    let more = match answer {
        Ok(()) => false,
        Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => true,
        Err(error) => return Err(error.into()),
    };
    let count = bytes as usize / size_of::<FILE_ALLOCATED_RANGE_BUFFER>();
    let ends = |part: &FILE_ALLOCATED_RANGE_BUFFER| {
        let start = part.FileOffset.cast_unsigned();
        (start, (start + part.Length.cast_unsigned()).min(size))
    };
    Ok((parts[..count.min(PARTS)].iter().map(ends).collect(), more))
}

#[cfg(test)]
#[path = "../../tests/unit/operations/exact.rs"]
mod tests;
