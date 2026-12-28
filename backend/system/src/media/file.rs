use super::MediaError;
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::windows::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::{AsHandle, BorrowedHandle},
    },
    path::Path,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_FLAG_OPEN_NO_RECALL,
};

/// A file open for preview. Others can still write, move and delete it.
#[derive(Debug)]
pub struct PreviewFile {
    file: File,
    size: u64,
}

impl PreviewFile {
    /// Opens a file that is on this PC. A cloud-only file gives [`MediaError::CloudOnly`].
    pub fn open(path: &Path) -> Result<Self, MediaError> {
        let file = open_shared(path)?;
        let size = file.metadata()?.len();
        Ok(Self { file, size })
    }

    /// Bytes in the file when it was opened.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Fills `buffer` from `position` and returns how many bytes it got. Fewer means the end.
    pub fn read_at(&self, position: u64, buffer: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0;
        while filled < buffer.len() {
            match self.file.seek_read(&mut buffer[filled..], position + filled as u64)? {
                0 => break,
                got => filled += got,
            }
        }
        Ok(filled)
    }
}

/// To hand the open file to another program.
impl AsHandle for PreviewFile {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        self.file.as_handle()
    }
}

/// Opens for reading. Rust already shares reading, writing and deleting with others.
pub fn open_shared(path: &Path) -> Result<File, MediaError> {
    // Asked before opening, because some cloud services download a file as soon as it is opened for reading.
    // Such a question opens the file without its content.
    if is_only_in_cloud(&fs::symlink_metadata(path)?) {
        return Err(MediaError::CloudOnly);
    }
    let file = OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_NO_RECALL.0).open(path)?;
    // The service may have taken it away just now.
    if is_only_in_cloud(&file.metadata()?) {
        return Err(MediaError::CloudOnly);
    }
    Ok(file)
}

/// Reading its content would start a download.
pub(crate) fn is_only_in_cloud(data: &Metadata) -> bool {
    let in_cloud = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    data.file_attributes() & in_cloud.0 != 0
}
