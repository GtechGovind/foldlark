//! The part of Windows that knows archives: `archiveint.dll`, which is libarchive as Microsoft builds it.
//!
//! Windows' own `tar.exe` uses it too. It is loaded when first needed and always by its full path.

use std::{
    ffi::{c_char, c_int, c_long, c_void},
    sync::OnceLock,
};

use windows::{
    Win32::System::{
        LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        SystemInformation::GetSystemDirectoryW,
    },
    core::{HSTRING, PCSTR},
};

use crate::error::{Code, NO_LIBRARY};

/// An archive that is read or written, or one entry. Only the library looks inside.
pub type Handle = *mut c_void;
pub type Text = *const c_char;
pub type Wide = *const u16;
pub type ReadBytes = extern "C" fn(Handle, *mut c_void, *mut *const c_void) -> isize;
pub type SeekTo = extern "C" fn(Handle, *mut c_void, i64, c_int) -> i64;
pub type WriteBytes = extern "C" fn(Handle, *mut c_void, *const c_void, usize) -> isize;

/// What the functions answer. Anything lower than `WARN` is an error.
pub const OK: c_int = 0;
pub const END: c_int = 1;
pub const RETRY: c_int = -10;
pub const WARN: c_int = -20;

/// Makes the table and fills it from the same lines.
macro_rules! functions {
    ($($name:ident($($argument:ty),*) $(-> $answer:ty)?;)*) => {
        pub struct Library { $(pub $name: unsafe extern "C" fn($($argument),*) $(-> $answer)?),* }

        fn load() -> Option<Library> {
            let mut system = [0_u16; 260];
            // SAFETY: Windows gets the size of the buffer. The library is never unloaded, so the functions stay
            // valid. Their types are those of libarchive's public headers, which has kept them since version 3.
            unsafe {
                let length = GetSystemDirectoryW(Some(&mut system)) as usize;
                let path = format!(r"{}\archiveint.dll", String::from_utf16(system.get(..length)?).ok()?);
                let library = LoadLibraryExW(&HSTRING::from(path), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                Some(Library { $($name: {
                    let name = concat!("archive_", stringify!($name), "\0");
                    let found = GetProcAddress(library, PCSTR(name.as_ptr()))?;
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($argument),*) $(-> $answer)?>(found)
                }),* })
            }
        }
    };
}

functions! {
    error_string(Handle) -> Text;
    filter_code(Handle, c_int) -> c_int;
    filter_count(Handle) -> c_int;
    format(Handle) -> c_int;

    read_new() -> Handle;
    read_free(Handle) -> c_int;
    read_support_filter_bzip2(Handle) -> c_int;
    read_support_filter_compress(Handle) -> c_int;
    read_support_filter_gzip(Handle) -> c_int;
    read_support_filter_lz4(Handle) -> c_int;
    read_support_filter_lzip(Handle) -> c_int;
    read_support_filter_lzma(Handle) -> c_int;
    read_support_filter_xz(Handle) -> c_int;
    read_support_filter_zstd(Handle) -> c_int;
    read_support_format_7zip(Handle) -> c_int;
    read_support_format_cab(Handle) -> c_int;
    read_support_format_iso9660(Handle) -> c_int;
    read_support_format_lha(Handle) -> c_int;
    read_support_format_rar(Handle) -> c_int;
    read_support_format_rar5(Handle) -> c_int;
    read_support_format_raw(Handle) -> c_int;
    read_support_format_tar(Handle) -> c_int;
    read_support_format_zip_seekable(Handle) -> c_int;
    read_add_passphrase(Handle, Text) -> c_int;
    read_set_callback_data(Handle, *mut c_void) -> c_int;
    read_set_read_callback(Handle, ReadBytes) -> c_int;
    read_set_seek_callback(Handle, SeekTo) -> c_int;
    read_open1(Handle) -> c_int;
    read_next_header(Handle, *mut Handle) -> c_int;
    read_data(Handle, *mut c_void, usize) -> isize;

    write_new() -> Handle;
    write_free(Handle) -> c_int;
    write_add_filter(Handle, c_int) -> c_int;
    write_set_format_7zip(Handle) -> c_int;
    write_set_format_pax_restricted(Handle) -> c_int;
    write_set_format_zip(Handle) -> c_int;
    write_set_format_option(Handle, Text, Text, Text) -> c_int;
    write_set_filter_option(Handle, Text, Text, Text) -> c_int;
    write_set_passphrase(Handle, Text) -> c_int;
    write_set_bytes_in_last_block(Handle, c_int) -> c_int;
    write_open(Handle, *mut c_void, *const c_void, WriteBytes, *const c_void) -> c_int;
    write_header(Handle, Handle) -> c_int;
    write_data(Handle, *const c_void, usize) -> isize;
    write_finish_entry(Handle) -> c_int;
    write_close(Handle) -> c_int;

    entry_new() -> Handle;
    entry_free(Handle);
    entry_filetype(Handle) -> u16;
    entry_hardlink_w(Handle) -> Wide;
    entry_is_encrypted(Handle) -> c_int;
    entry_mtime(Handle) -> i64;
    entry_mtime_is_set(Handle) -> c_int;
    entry_mtime_nsec(Handle) -> c_long;
    entry_pathname(Handle) -> Text;
    entry_pathname_w(Handle) -> Wide;
    entry_size(Handle) -> i64;
    entry_size_is_set(Handle) -> c_int;
    entry_symlink_w(Handle) -> Wide;
    entry_copy_pathname_w(Handle, Wide);
    entry_set_filetype(Handle, u32);
    entry_set_mtime(Handle, i64, c_long);
    entry_set_perm(Handle, u16);
    entry_set_size(Handle, i64);
}

/// The functions, or that this Windows does not have them.
pub fn library() -> Result<&'static Library, Code> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    LIBRARY.get_or_init(load).as_ref().ok_or(NO_LIBRARY)
}
