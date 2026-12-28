//! Memory that the app and a plugin both see, for pictures and sound.

use std::{
    io,
    os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
    ptr,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE},
        System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            PAGE_READWRITE, UnmapViewOfFile,
        },
    },
    core::PCWSTR,
};

/// The other side may change it at any time, so it is only ever copied, and nothing in it is believed.
pub struct SharedMemory {
    handle: OwnedHandle,
    start: MEMORY_MAPPED_VIEW_ADDRESS,
    size: usize,
}

// SAFETY: it owns the memory, which is not tied to a thread. Reading and writing are plain copies of bytes.
unsafe impl Send for SharedMemory {}
// SAFETY: as above.
unsafe impl Sync for SharedMemory {}

impl SharedMemory {
    /// New memory without a name. Only who gets its handle sees it.
    pub fn new(size: usize) -> io::Result<Self> {
        let (high, low) = ((size as u64 >> 32) as u32, size as u32);
        // SAFETY: the new handle has no other owner.
        let handle = unsafe {
            let handle = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, high, low, PCWSTR::null())?;
            OwnedHandle::from_raw_handle(handle.0)
        };
        Self::open(handle, size)
    }

    /// The memory of the other side. Fails when it is smaller than `size`.
    pub fn open(handle: OwnedHandle, size: usize) -> io::Result<Self> {
        // SAFETY: the handle is ours and open. Windows checks that the memory is large enough.
        let start =
            unsafe { MapViewOfFile(HANDLE(handle.as_raw_handle()), FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size) };
        if start.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, start, size })
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// A copy of `count` bytes from `at`. `None` when there are not so many.
    pub fn read(&self, at: usize, count: usize) -> Option<Vec<u8>> {
        at.checked_add(count).filter(|end| *end <= self.size)?;
        let mut bytes = Vec::with_capacity(count);
        // SAFETY: both places have room for `count` bytes, and afterwards all of them are filled.
        unsafe {
            ptr::copy_nonoverlapping(self.start.Value.cast::<u8>().add(at), bytes.as_mut_ptr(), count);
            bytes.set_len(count);
        }
        Some(bytes)
    }

    /// Whether `bytes` had room at `at`.
    #[must_use]
    pub fn write(&self, at: usize, bytes: &[u8]) -> bool {
        let fits = at.checked_add(bytes.len()).is_some_and(|end| end <= self.size);
        if fits {
            // SAFETY: there is room for all bytes.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), self.start.Value.cast::<u8>().add(at), bytes.len());
            }
        }
        fits
    }
}

impl AsHandle for SharedMemory {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        self.handle.as_handle()
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        // SAFETY: it was mapped once and nobody uses it any more. An error would only leave it until the end.
        let _ = unsafe { UnmapViewOfFile(self.start) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/shared.rs"]
mod tests;
