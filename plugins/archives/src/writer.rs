//! Writes a new archive.

use std::{
    ffi::{CString, c_int, c_void},
    io::Write,
    path::Path,
    ptr,
};

use plugin_api::archives::{Format, How, Level, Password};

use crate::{
    error::{Code, io_code},
    library::{Handle, Library, OK, WARN, library},
    parts::Output,
    reader::{Reader, SEVEN_ZIP, TAR, ZIP},
    talk::Talk,
};

/// Packs a whole tar with Zstandard.
const ZSTD: c_int = 14;
/// Those of the library's filters that can be written: gzip, bzip2, xz, Zstandard. Zero is none.
const FILTERS: [c_int; 5] = [0, 1, 2, 6, ZSTD];

pub struct Writer<'a> {
    library: &'static Library,
    archive: Handle,
    entry: Handle,
    /// The library holds its address, so it stays in one place.
    target: Box<Target<'a>>,
}

struct Target<'a> {
    talk: &'a Talk<'a>,
    /// `None` once it is finished.
    output: Option<Output>,
    failed: Option<Code>,
}

/// What a changed archive must be like to stay the same kind.
#[derive(Clone, Copy)]
pub struct Shape {
    kind: c_int,
    filter: c_int,
}

impl Shape {
    /// `None` for what can only be read. Known after the first entry.
    pub fn of(reader: &Reader) -> Option<Self> {
        let (kind, filter) = (reader.kind(), reader.filter());
        let can = !reader.is_cut()
            && match kind {
                ZIP | SEVEN_ZIP => filter == 0,
                TAR => FILTERS.contains(&filter),
                _ => false,
            };
        can.then_some(Self { kind, filter })
    }

    pub fn can_lock(self) -> bool {
        self.kind == ZIP
    }
}

impl From<Format> for Shape {
    fn from(format: Format) -> Self {
        match format {
            Format::Zip => Self { kind: ZIP, filter: 0 },
            Format::SevenZip => Self { kind: SEVEN_ZIP, filter: 0 },
            Format::TarZst => Self { kind: TAR, filter: ZSTD },
        }
    }
}

extern "C" fn write(_: Handle, target: *mut c_void, bytes: *const c_void, length: usize) -> isize {
    // SAFETY: the library gives back the address from `Writer::new`, calls only while the writer lives and is
    // in use by one thread, and its bytes have the length it says.
    unsafe {
        let target = &mut *target.cast::<Target>();
        let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), length);
        let Some(output) = &mut target.output else { return -1 };
        // Completing a large archive is one long call of the library, so this is where it can be stopped.
        let written = target.talk.tick().and_then(|()| output.write_all(bytes).map_err(|error| io_code(&error)));
        match written {
            Ok(()) => length as isize,
            Err(code) => {
                target.failed = Some(code);
                -1
            }
        }
    }
}

impl<'a> Writer<'a> {
    pub fn create(path: &Path, how: &How, talk: &'a Talk<'a>) -> Result<Self, Code> {
        let output = Output::new(path, how.part_size)?;
        Self::new(output, how.format.into(), how.level, how.password.as_ref(), talk)
    }

    pub fn new(
        output: Output,
        shape: Shape,
        level: Level,
        password: Option<&Password>,
        talk: &'a Talk<'a>,
    ) -> Result<Self, Code> {
        let library = library()?;
        let mut target = Box::new(Target { talk, output: Some(output), failed: None });
        // SAFETY: archive and entry are new and used by this thread only, and `drop` frees them. `target` lives
        // as long as the writer, in a box, so its address stays.
        unsafe {
            let (archive, entry) = ((library.write_new)(), (library.entry_new)());
            let address = (&raw mut *target).cast();
            let writer = Self { library, archive, entry, target };
            if archive.is_null() || entry.is_null() {
                return Err("failed");
            }
            let set_kind = match shape.kind {
                ZIP => library.write_set_format_zip,
                SEVEN_ZIP => library.write_set_format_7zip,
                _ => library.write_set_format_pax_restricted,
            };
            writer.check(set_kind(archive))?;
            if shape.filter != 0 {
                writer.check((library.write_add_filter)(archive, shape.filter))?;
            }
            writer.set_level(shape, level)?;
            if shape.kind != SEVEN_ZIP {
                writer.set(library.write_set_format_option, c"hdrcharset", c"UTF-8")?;
            }
            if let Some(Password(password)) = password {
                if !shape.can_lock() || password.is_empty() {
                    return Err("archive_cannot_lock");
                }
                let password = CString::new(password.as_str()).map_err(|_| "archive_cannot_lock")?;
                let set =
                    (library.write_set_format_option)(archive, ptr::null(), c"encryption".as_ptr(), c"aes256".as_ptr());
                // Here a warning means that it would not be locked.
                if set != OK || (library.write_set_passphrase)(archive, password.as_ptr()) != OK {
                    return Err("archive_cannot_lock");
                }
            }
            // Nothing is added behind the end.
            writer.check((library.write_set_bytes_in_last_block)(archive, 1))?;
            writer.check((library.write_open)(archive, address, ptr::null(), write, ptr::null()))?;
            Ok(writer)
        }
    }

    fn set_level(&self, shape: Shape, level: Level) -> Result<(), Code> {
        let choose = |fast, normal, small| match level {
            Level::Fast => fast,
            Level::Normal => normal,
            Level::Small => small,
        };
        let level = match shape.filter {
            0 if shape.kind == TAR => return Ok(()),
            ZSTD => choose(c"1", c"6", c"19"),
            0 if shape.kind == SEVEN_ZIP => choose(c"1", c"5", c"9"),
            _ => choose(c"1", c"6", c"9"),
        };
        let is_filter = shape.filter != 0;
        let option =
            if is_filter { self.library.write_set_filter_option } else { self.library.write_set_format_option };
        self.set(option, c"compression-level", level)?;
        if is_filter {
            // Uses all processors. An older Windows does not know this, and is only slower.
            let _ = self.set(option, c"threads", c"0");
        }
        Ok(())
    }

    fn set(
        &self,
        option: unsafe extern "C" fn(Handle, *const i8, *const i8, *const i8) -> c_int,
        name: &std::ffi::CStr,
        value: &std::ffi::CStr,
    ) -> Result<(), Code> {
        // SAFETY: the archive is open and the texts live through the call.
        self.check(unsafe { option(self.archive, ptr::null(), name.as_ptr(), value.as_ptr()) })
    }

    /// Begins an entry of `size` bytes. A folder has none.
    pub fn begin(&mut self, name: &str, folder: bool, size: u64, modified: (i64, u32)) -> Result<(), Code> {
        let wide = zero_ended(name);
        // SAFETY: the entry is ours, and the library copies the name.
        unsafe {
            (self.library.entry_copy_pathname_w)(self.entry, wide.as_ptr());
            (self.library.entry_set_filetype)(self.entry, if folder { 0o040_000 } else { 0o100_000 });
            (self.library.entry_set_perm)(self.entry, if folder { 0o755 } else { 0o644 });
            (self.library.entry_set_size)(self.entry, size.cast_signed());
            (self.library.entry_set_mtime)(self.entry, modified.0, modified.1.cast_signed());
            self.check((self.library.write_header)(self.archive, self.entry))
        }
    }

    /// Begins an entry with everything that the current one of `reader` has, but under `name`.
    pub fn begin_like(&mut self, reader: &Reader, name: Option<&str>) -> Result<(), Code> {
        // SAFETY: the entry belongs to the reader, which stays at it, and the library copies the name.
        unsafe {
            if let Some(name) = name {
                (self.library.entry_copy_pathname_w)(reader.entry(), zero_ended(name).as_ptr());
            }
            self.check((self.library.write_header)(self.archive, reader.entry()))
        }
    }

    pub fn write_data(&mut self, mut bytes: &[u8]) -> Result<(), Code> {
        while !bytes.is_empty() {
            // SAFETY: the bytes have the length we say.
            let count = unsafe { (self.library.write_data)(self.archive, bytes.as_ptr().cast(), bytes.len()) };
            match usize::try_from(count) {
                // It takes no more than the size that was announced.
                Ok(0) => return Err("changed"),
                Ok(count) => bytes = bytes.get(count..).unwrap_or_default(),
                Err(_) => return Err(self.problem()),
            }
        }
        Ok(())
    }

    pub fn end_entry(&mut self) -> Result<(), Code> {
        // SAFETY: the archive is open.
        self.check(unsafe { (self.library.write_finish_entry)(self.archive) })
    }

    /// Completes the archive. Without this it is no archive yet.
    pub fn finish(mut self) -> Result<(), Code> {
        // SAFETY: the archive is open.
        self.check(unsafe { (self.library.write_close)(self.archive) })?;
        self.target.output.take().map_or(Ok(()), Output::finish).map_err(|error| io_code(&error))
    }

    fn check(&self, answer: c_int) -> Result<(), Code> {
        if answer == OK || answer == WARN { Ok(()) } else { Err(self.problem()) }
    }

    fn problem(&self) -> Code {
        self.target.failed.unwrap_or("archive_not_made")
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        // What is still held back must not be written any more.
        self.target.output = None;
        // SAFETY: only this writer has the two, and nothing uses them afterwards.
        unsafe {
            (self.library.write_free)(self.archive);
            (self.library.entry_free)(self.entry);
        }
    }
}

fn zero_ended(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
