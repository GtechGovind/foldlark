//! What a program with admin rights does for itself before anything else.

use std::io;

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE, LUID},
        Security::{
            AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_BACKUP_NAME, SE_DEBUG_NAME,
            SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
        },
        System::{
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{Error, PCWSTR},
};

/// From now on this program loads libraries only from Windows' own folder, and not from the one it lies in,
/// where any program of the user could have put one.
pub fn only_windows_libraries() -> io::Result<()> {
    // SAFETY: changes only where this process looks for libraries.
    Ok(unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }?)
}

/// Lets this program read and give back the rights of every item. Only an administrator may.
pub fn allow_all_files() -> io::Result<()> {
    allow(&[SE_BACKUP_NAME, SE_RESTORE_NAME])
}

/// Lets this program see which program is at the other end of a pipe, also when that runs as another user.
/// Only an administrator may.
pub fn allow_seeing_programs() -> io::Result<()> {
    allow(&[SE_DEBUG_NAME])
}

fn allow(names: &[PCWSTR]) -> io::Result<()> {
    let mut token = HANDLE::default();
    // SAFETY: the token is closed once, after its last use.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let done = names.iter().try_for_each(|name| enable(token, *name));
        CloseHandle(token)?;
        done
    }
}

/// # Safety
/// `token` must be open.
unsafe fn enable(token: HANDLE, name: PCWSTR) -> io::Result<()> {
    let mut id = LUID::default();
    // SAFETY: the caller keeps the token open, and everything else outlives the calls.
    unsafe {
        LookupPrivilegeValueW(None, name, &mut id)?;
        let on = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        AdjustTokenPrivileges(token, false, Some(&on), 0, None, None)?;
        // Windows calls it a success also when the user does not have the right.
        if GetLastError() == ERROR_NOT_ALL_ASSIGNED { Err(Error::from(ERROR_NOT_ALL_ASSIGNED).into()) } else { Ok(()) }
    }
}
