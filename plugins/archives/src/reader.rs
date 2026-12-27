//! Reads any archive, entry by entry.

use std::{
    ffi::{CStr, CString, c_int, c_void},
    io::{Read, Seek, SeekFrom},
    path::Path,
    ptr,
};

use plugin_api::archives::Password;

use crate::{
    error::{Code, DAMAGED, NEEDS_PASSWORD, OTHER_LOCK, TOO_MANY, UNKNOWN, WRONG_PASSWORD, io_code},
    library::{END, Handle, Library, OK, RETRY, WARN, library},
    parts::{PART_MISSING, Parts},
    talk::Talk,
    text::{from_old_windows, wide},
};

const BUFFER: usize = 256 << 10;
/// More entries would take gigabytes of memory only for their names.
const MOST: u32 = 1_000_000;
/// Of a disc.
const SECTOR: usize = 2048;

/// The kinds of archives, as the library numbers them. The lower half says more, which does not matter here.
const KIND: c_int = 0xff_0000;
pub const TAR: c_int = 0x3_0000;
pub const ISO: c_int = 0x4_0000;
pub const ZIP: c_int = 0x5_0000;
/// One packed file without a name, such as `notes.txt.gz`.
pub const ONE_FILE: c_int = 0x9_0000;
pub const SEVEN_ZIP: c_int = 0xe_0000;

const FILE: u16 = 0o100_000;
const FOLDER: u16 = 0o040_000;

pub struct Reader<'a> {
    library: &'static Library,
    archive: Handle,
    entry: Handle,
    /// The library holds its address, so it stays in one place.
    source: Box<Source<'a>>,
    has_password: bool,
    /// The name for the content of a file such as `notes.txt.gz`.
    only_name: String,
    entries: u32,
}

struct Source<'a> {
    parts: Parts,
    talk: &'a Talk<'a>,
    buffer: Vec<u8>,
    failed: Option<Code>,
}

pub enum Kind {
    File,
    Folder,
    /// Points to another place by its name.
    Link(String),
    /// Is the same file as an entry before it.
    SameAs(String),
    /// A device or something else that Windows does not have.
    Other,
}

pub struct Item {
    /// As the archive has it. Not safe to use.
    pub name: String,
    pub kind: Kind,
    pub size: Option<u64>,
    /// Seconds since 1970, and the part of a second.
    pub modified: Option<(i64, u32)>,
    pub locked: bool,
}

extern "C" fn read(_: Handle, source: *mut c_void, bytes: *mut *const c_void) -> isize {
    // SAFETY: the library gives back the address from `Reader::open`, and calls only while the reader lives
    // and is in use by one thread. The bytes stay in place until the next call.
    unsafe {
        let source = &mut *source.cast::<Source>();
        // Passing over a large entry is one long call of the library, so this is where it can be stopped.
        if let Err(code) = source.talk.tick() {
            source.failed = Some(code);
            return -1;
        }
        *bytes = source.buffer.as_ptr().cast();
        match source.parts.read(&mut source.buffer) {
            Ok(count) => {
                source.talk.consumed(count as u64, source.parts.size());
                count as isize
            }
            Err(error) => {
                source.failed = Some(io_code(&error));
                -1
            }
        }
    }
}

extern "C" fn seek(_: Handle, source: *mut c_void, by: i64, from: c_int) -> i64 {
    // SAFETY: as in `read`.
    let source = unsafe { &mut *source.cast::<Source>() };
    let to = match from {
        0 => SeekFrom::Start(by.max(0) as u64),
        1 => SeekFrom::Current(by),
        _ => SeekFrom::End(by),
    };
    source.parts.seek(to).map_or(-1, |at| at as i64)
}

impl<'a> Reader<'a> {
    pub fn open(path: &Path, password: Option<&Password>, talk: &'a Talk<'a>) -> Result<Self, Code> {
        let library = library()?;
        let mut source = Box::new(Source { parts: Parts::open(path)?, talk, buffer: vec![0; BUFFER], failed: None });
        // An empty file is no archive, but the library would take it for one.
        if source.parts.size() == 0 {
            return Err(UNKNOWN);
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // SAFETY: the archive is new and used by this thread only. `source` lives as long as the reader, in a
        // box, so its address stays. `drop` frees the archive.
        unsafe {
            let archive = (library.read_new)();
            if archive.is_null() {
                return Err("failed");
            }
            let address = (&raw mut *source).cast();
            let reader = Self {
                library,
                archive,
                entry: ptr::null_mut(),
                source,
                has_password: password.is_some(),
                only_name: name,
                entries: 0,
            };
            // Named one by one: "all" would also start other programs to unpack rare kinds.
            for add in [
                library.read_support_filter_bzip2,
                library.read_support_filter_compress,
                library.read_support_filter_gzip,
                library.read_support_filter_lz4,
                library.read_support_filter_lzip,
                library.read_support_filter_lzma,
                library.read_support_filter_xz,
                library.read_support_filter_zstd,
                library.read_support_format_7zip,
                library.read_support_format_cab,
                library.read_support_format_iso9660,
                library.read_support_format_lha,
                library.read_support_format_rar,
                library.read_support_format_rar5,
                library.read_support_format_raw,
                library.read_support_format_tar,
                library.read_support_format_zip_seekable,
            ] {
                // One that this Windows lacks only means that such a file is not known.
                add(archive);
            }
            if let Some(Password(password)) = password {
                let password = CString::new(password.as_str()).map_err(|_| WRONG_PASSWORD)?;
                (library.read_add_passphrase)(archive, password.as_ptr());
            }
            (library.read_set_callback_data)(archive, address);
            (library.read_set_read_callback)(archive, read);
            (library.read_set_seek_callback)(archive, seek);
            if (library.read_open1)(archive) < WARN { Err(reader.problem()) } else { Ok(reader) }
        }
    }

    /// Bytes of the archive itself.
    pub fn size(&self) -> u64 {
        self.source.parts.size()
    }

    /// The archive is cut into several files.
    pub fn is_cut(&self) -> bool {
        self.source.parts.count() > 1
    }

    /// A disc image with another format inside, which holds the real content. Our part has only a note about it.
    pub fn is_disc_only(&mut self, files: u64) -> bool {
        if self.kind() != ISO || files > 1 {
            return false;
        }
        let mut sectors = vec![0; 16 * SECTOR];
        let parts = &mut self.source.parts;
        parts.seek(SeekFrom::Start(16 * SECTOR as u64)).is_ok()
            && parts.read_exact(&mut sectors).is_ok()
            && sectors.chunks(SECTOR).any(|sector| sector[1..].starts_with(b"NSR0"))
    }

    /// Goes to the next entry. What was not read of the last one is passed over.
    pub fn next_item(&mut self) -> Result<Option<Item>, Code> {
        loop {
            // SAFETY: the archive is open, and the entry belongs to it until the next call.
            match unsafe { (self.library.read_next_header)(self.archive, &mut self.entry) } {
                END => return Ok(None),
                RETRY => {}
                OK | WARN => break,
                _ => return Err(self.problem()),
            }
        }
        self.entries += 1;
        if self.entries > MOST {
            return Err(TOO_MANY);
        }
        let is_one_file = self.kind() == ONE_FILE;
        // Everything passes for a file without a name. Only a packed one is of use.
        if is_one_file && self.filter() == 0 {
            return Err(self.damaged(UNKNOWN));
        }
        let mut item = self.item();
        if is_one_file {
            item.name.clone_from(&self.only_name);
        }
        Ok(Some(item))
    }

    fn item(&self) -> Item {
        let (library, entry) = (self.library, self.entry);
        // SAFETY: the entry is valid until the next header, and texts are copied at once.
        unsafe {
            let name = wide((library.entry_pathname_w)(entry)).unwrap_or_else(|| {
                let bytes = (library.entry_pathname)(entry);
                if bytes.is_null() { String::new() } else { from_old_windows(CStr::from_ptr(bytes).to_bytes()) }
            });
            let kind = if let Some(other) = wide((library.entry_hardlink_w)(entry)) {
                Kind::SameAs(other)
            } else if let Some(target) = wide((library.entry_symlink_w)(entry)) {
                Kind::Link(target)
            } else {
                match (library.entry_filetype)(entry) {
                    FOLDER => Kind::Folder,
                    // Some archives do not say what it is. Then it is a file.
                    FILE | 0 => Kind::File,
                    _ => Kind::Other,
                }
            };
            let has_size = (library.entry_size_is_set)(entry) != 0;
            let has_date = (library.entry_mtime_is_set)(entry) != 0;
            Item {
                name,
                kind,
                size: has_size.then(|| (library.entry_size)(entry).max(0) as u64),
                modified: has_date.then(|| {
                    ((library.entry_mtime)(entry), u32::try_from((library.entry_mtime_nsec)(entry)).unwrap_or(0))
                }),
                locked: (library.entry_is_encrypted)(entry) > 0,
            }
        }
    }

    /// Reads on in the current entry. Zero at its end.
    pub fn read_data(&mut self, buffer: &mut [u8]) -> Result<usize, Code> {
        loop {
            // SAFETY: the buffer has the length we say.
            let count = unsafe { (self.library.read_data)(self.archive, buffer.as_mut_ptr().cast(), buffer.len()) };
            match usize::try_from(count) {
                Ok(count) => return Ok(count),
                Err(_) if count == RETRY as isize => {}
                Err(_) => return Err(self.problem()),
            }
        }
    }

    /// Which kind of archive it is. Known after the first entry.
    pub fn kind(&self) -> c_int {
        // SAFETY: the archive is open.
        unsafe { (self.library.format)(self.archive) & KIND }
    }

    /// How the whole archive is packed, such as with gzip. Zero for not at all.
    pub fn filter(&self) -> c_int {
        // SAFETY: the archive is open. The last of the filters is the file itself.
        unsafe {
            if (self.library.filter_count)(self.archive) > 1 { (self.library.filter_code)(self.archive, 0) } else { 0 }
        }
    }

    /// The entry the reader is at, for copying it to another archive.
    pub(crate) fn entry(&self) -> Handle {
        self.entry
    }

    /// Why the last call failed.
    fn problem(&self) -> Code {
        if let Some(code) = self.source.failed {
            return code;
        }
        // SAFETY: the archive is open, and the text is copied before the next call.
        let text = unsafe {
            let text = (self.library.error_string)(self.archive);
            if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().to_lowercase() }
        };
        if text.contains("passphrase") {
            return if self.has_password { WRONG_PASSWORD } else { NEEDS_PASSWORD };
        }
        if text.contains("encrypt") || text.contains("decrypt") {
            return OTHER_LOCK;
        }
        // The old way to lock a zip lets one wrong password in 256 through. Its content is then rubbish.
        // SAFETY: the entry stays valid until the next header.
        if self.has_password && self.entries > 0 && unsafe { (self.library.entry_is_encrypted)(self.entry) } > 0 {
            return WRONG_PASSWORD;
        }
        if text.contains("unrecognized") || text.contains("unsupported") || text.contains("not supported") {
            return self.damaged(UNKNOWN);
        }
        self.damaged(DAMAGED)
    }

    fn damaged(&self, code: Code) -> Code {
        if self.is_cut() { PART_MISSING } else { code }
    }
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        // SAFETY: only this reader has the archive, and nothing uses it afterwards.
        unsafe { (self.library.read_free)(self.archive) };
    }
}
