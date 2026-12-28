//! What a file holds beside its content: extra streams, such as the mark of a download, and extended attributes.

use std::{ffi::c_void, fs::File, os::windows::io::AsRawHandle, ptr::null_mut};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        BACKUP_ALTERNATE_DATA, BACKUP_EA_DATA, BackupRead, BackupSeek, BackupWrite, GetVolumeInformationByHandleW,
    },
    System::SystemServices::FILE_NAMED_STREAMS,
};

use super::OperationError;

/// Windows puts this in front of every stream: its kind, attributes, size and the length of its name.
const HEAD: usize = 20;
const PIECE: usize = 64 << 10;

/// Whether the drive of this file can hold them. FAT cannot, and there Windows leaves them out too.
pub(super) fn has_streams(file: &File) -> bool {
    drive_can(file, FILE_NAMED_STREAMS)
}

/// Whether the drive of this file has a feature, by one of the `FILE_…` numbers of Windows.
pub(super) fn drive_can(file: &File, feature: u32) -> bool {
    let mut can = 0;
    // SAFETY: the file is open, and the number lives through the call.
    let known = unsafe {
        GetVolumeInformationByHandleW(HANDLE(file.as_raw_handle()), None, None, None, Some(&raw mut can), None)
    };
    known.is_ok() && can & feature != 0
}

/// Copies all of them, but not the content itself.
pub(super) fn copy_streams(source: &File, target: &File) -> Result<(), OperationError> {
    let mut reader = Reader { file: HANDLE(source.as_raw_handle()), context: null_mut() };
    let mut writer = Writer { file: HANDLE(target.as_raw_handle()), context: null_mut() };
    let mut head = Vec::new();
    let mut piece = vec![0; PIECE];
    loop {
        head.resize(HEAD, 0);
        match reader.read(&mut head)? {
            0 => return Ok(()),
            HEAD => {}
            _ => return Err(OperationError::Failed),
        }
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (kind, name) = (number(0), number(16) as usize);
        let mut size = u64::from(number(8)) | u64::from(number(12)) << 32;
        if kind != BACKUP_ALTERNATE_DATA.0 && kind != BACKUP_EA_DATA.0 {
            reader.skip(name as u64 + size, &mut piece)?;
            continue;
        }
        head.resize(HEAD + name, 0);
        reader.fill(&mut head[HEAD..])?;
        writer.write(&head)?;
        while size > 0 {
            let length = PIECE.min(usize::try_from(size).unwrap_or(PIECE));
            reader.fill(&mut piece[..length])?;
            writer.write(&piece[..length])?;
            size -= length as u64;
        }
    }
}

struct Reader {
    file: HANDLE,
    /// Windows keeps its place here between the calls.
    context: *mut c_void,
}

impl Reader {
    fn read(&mut self, piece: &mut [u8]) -> Result<usize, OperationError> {
        let mut read = 0;
        // SAFETY: the file outlives this reader, and Windows gets the real size of `piece`.
        unsafe { BackupRead(self.file, piece, &raw mut read, false, false, &raw mut self.context)? };
        Ok(read as usize)
    }

    fn fill(&mut self, mut piece: &mut [u8]) -> Result<(), OperationError> {
        while !piece.is_empty() {
            match self.read(piece)? {
                0 => return Err(OperationError::Failed),
                length => piece = &mut piece[length..],
            }
        }
        Ok(())
    }

    /// Goes to the next stream. `piece` is room for what has to be read on the way.
    fn skip(&mut self, bytes: u64, piece: &mut [u8]) -> Result<(), OperationError> {
        let (mut low, mut high) = (0, 0);
        // Windows stops at the start of the next stream and calls that an error, so only the numbers count.
        // SAFETY: as above, and both numbers live through the call.
        let _ = unsafe {
            BackupSeek(
                self.file,
                bytes as u32,
                (bytes >> 32) as u32,
                &raw mut low,
                &raw mut high,
                &raw mut self.context,
            )
        };
        // Some versions of Windows do not move at all in a file with gaps.
        let mut left = bytes.saturating_sub(u64::from(low) | u64::from(high) << 32);
        while left > 0 {
            let length = piece.len().min(usize::try_from(left).unwrap_or(piece.len()));
            self.fill(&mut piece[..length])?;
            left -= length as u64;
        }
        Ok(())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: this only frees what Windows keeps in the context.
        let _ = unsafe { BackupRead(self.file, &mut [], &mut 0, true, false, &raw mut self.context) };
    }
}

struct Writer {
    file: HANDLE,
    context: *mut c_void,
}

impl Writer {
    fn write(&mut self, piece: &[u8]) -> Result<(), OperationError> {
        let mut written = 0;
        // SAFETY: the file outlives this writer, and Windows gets the real size of `piece`.
        unsafe { BackupWrite(self.file, piece, &raw mut written, false, false, &raw mut self.context)? };
        if written as usize == piece.len() { Ok(()) } else { Err(OperationError::Failed) }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: this only frees what Windows keeps in the context.
        let _ = unsafe { BackupWrite(self.file, &[], &mut 0, true, false, &raw mut self.context) };
    }
}
