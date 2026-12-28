//! The one open file, as Windows' own readers want it.

use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::fs::FileExt,
    slice,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use windows::{
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_FALSE, S_OK, STG_E_ACCESSDENIED},
        System::Com::{
            ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG, STGC, STGTY_STREAM,
            STREAM_SEEK, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
        },
    },
    core::{HRESULT, Ref, Result, implement},
};

/// A file that several readers use at the same time, each at its own place.
#[derive(Clone)]
pub struct Input {
    file: Arc<File>,
    size: u64,
    /// Bytes that are read instead of those in the file, each with its place.
    changes: Arc<Vec<(usize, Vec<u8>)>>,
}

impl Input {
    pub fn new(file: File) -> io::Result<Self> {
        let size = file.metadata()?.len();
        Ok(Self { file: Arc::new(file), size, changes: Arc::default() })
    }

    /// The same file, but with other bytes at some places.
    pub fn changed(&self, changes: Vec<(usize, Vec<u8>)>) -> Self {
        Self { changes: Arc::new(changes), ..self.clone() }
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
        for (start, new) in self.changes.iter() {
            for (byte, at) in new.iter().zip(*start as u64..) {
                let place = at.checked_sub(position).and_then(|at| buffer[..filled].get_mut(at as usize));
                if let Some(place) = place {
                    *place = *byte;
                }
            }
        }
        Ok(filled)
    }

    /// The whole file, unless it has more than `most` bytes.
    pub fn read_all(&self, most: u64) -> std::result::Result<Vec<u8>, &'static str> {
        if self.size > most {
            return Err("too_large");
        }
        let mut bytes = vec![0; self.size as usize];
        let got = self.read_at(0, &mut bytes).map_err(|_| "read_failed")?;
        bytes.truncate(got);
        Ok(bytes)
    }

    pub fn stream(&self) -> IStream {
        Stream { input: self.clone(), at: AtomicU64::new(0) }.into()
    }
}

#[implement(IStream)]
struct Stream {
    input: Input,
    at: AtomicU64,
}

impl ISequentialStream_Impl for Stream_Impl {
    fn Read(&self, to: *mut c_void, count: u32, got: *mut u32) -> HRESULT {
        if to.is_null() {
            return E_POINTER;
        }
        // SAFETY: the caller promises room for `count` bytes.
        let buffer = unsafe { slice::from_raw_parts_mut(to.cast::<u8>(), count as usize) };
        let at = self.at.load(Ordering::Relaxed);
        let Ok(filled) = self.input.read_at(at, buffer) else { return E_FAIL };
        self.at.store(at + filled as u64, Ordering::Relaxed);
        if !got.is_null() {
            // SAFETY: the caller gave a place for a number.
            unsafe { *got = filled as u32 };
        }
        if filled < buffer.len() { S_FALSE } else { S_OK }
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for Stream_Impl {
    fn Seek(&self, by: i64, from: STREAM_SEEK, new: *mut u64) -> Result<()> {
        let from = match from {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => self.at.load(Ordering::Relaxed),
            STREAM_SEEK_END => self.input.size,
            _ => return Err(E_INVALIDARG.into()),
        };
        let at = from.checked_add_signed(by).ok_or(E_INVALIDARG)?;
        self.at.store(at, Ordering::Relaxed);
        if !new.is_null() {
            // SAFETY: the caller gave a place for a number.
            unsafe { *new = at };
        }
        Ok(())
    }

    fn Stat(&self, facts: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if facts.is_null() {
            return Err(E_POINTER.into());
        }
        let found = STATSTG { r#type: STGTY_STREAM.0 as u32, cbSize: self.input.size, ..Default::default() };
        // SAFETY: the caller gave a place for the facts, which holds nothing yet.
        unsafe { facts.write(found) };
        Ok(())
    }

    fn Clone(&self) -> Result<IStream> {
        let at = AtomicU64::new(self.at.load(Ordering::Relaxed));
        Ok(Stream { input: self.input.clone(), at }.into())
    }

    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }

    fn Revert(&self) -> Result<()> {
        Ok(())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
