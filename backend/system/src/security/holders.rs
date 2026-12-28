//! Which programs have a file open, and how to make one let go.

use std::{
    collections::VecDeque,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, FILETIME, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WIN32_ERROR, WPARAM},
        System::{
            RestartManager::{
                CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RM_UNIQUE_PROCESS, RmConsole, RmEndSession, RmGetList,
                RmMainWindow, RmOtherWindow, RmRegisterResources, RmStartSession, RmUnknownApp,
            },
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE},
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
};

use crate::operations::OperationError;

/// Asking about more files at once takes Windows seconds.
const MOST_FILES: usize = 200;
/// Programs may come between the question how many there are and the answer.
const TRIES: usize = 4;
/// A program that was ended has let go of its files by then.
const END_WAIT: u32 = 3_000;

/// A program that has a file open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    id: u32,
    /// With the id this names one program for ever. Windows gives an id to another one later.
    started: u64,
    /// As the user knows it, such as "Notepad".
    pub name: String,
    /// It has a window that can be asked to close.
    pub can_close: bool,
    /// Never for Windows itself, for services and for our own app.
    pub can_end: bool,
}

/// Finds the programs that hold any of `files`, or a file inside one of them. Of many files it asks only for some.
pub fn holders(files: &[PathBuf]) -> Result<Vec<Holder>, OperationError> {
    let mut names = Vec::new();
    let mut left: VecDeque<PathBuf> = files.iter().cloned().collect();
    // Links are asked for themselves, so no loop is possible.
    while let Some(path) = left.pop_front().filter(|_| names.len() < MOST_FILES) {
        if path.symlink_metadata().is_ok_and(|data| data.is_dir()) {
            // A folder that cannot be read has nothing to ask for.
            left.extend(path.read_dir().into_iter().flatten().flatten().take(MOST_FILES).map(|entry| entry.path()));
        } else {
            names.push(path);
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let session = Session::start()?;
    session.add(&names)?;
    let mut found: Vec<Holder> = session.list()?.iter().map(holder).collect();
    found.sort_by(|one, other| one.name.cmp(&other.name).then(one.id.cmp(&other.id)));
    Ok(found)
}

/// Asks the windows of a program to close, as the X does. It may ask the user to save, or stay open.
pub fn close(holder: &Holder) -> Result<(), OperationError> {
    // It must still be the program that the user saw.
    holder.open(PROCESS_QUERY_LIMITED_INFORMATION.0)?;
    let mut search = Search { id: holder.id, asked: false };
    // SAFETY: `search` lives until the call returns, and `ask_window` is made for exactly this type.
    unsafe { EnumWindows(Some(ask_window), LPARAM(std::ptr::from_mut(&mut search) as isize)) }?;
    if search.asked { Ok(()) } else { Err(OperationError::NotFound) }
}

/// Ends a program at once. What it had not saved is lost, so the user must have agreed.
pub fn end(holder: &Holder) -> Result<(), OperationError> {
    if !holder.can_end {
        return Err(OperationError::AccessDenied);
    }
    let process = holder.open(PROCESS_TERMINATE.0 | PROCESS_SYNCHRONIZE.0 | PROCESS_QUERY_LIMITED_INFORMATION.0)?;
    let handle = raw(&process);
    // SAFETY: the handle is open until `process` is dropped, and it has the right to end the program.
    let gone = unsafe {
        TerminateProcess(handle, 1)?;
        WaitForSingleObject(handle, END_WAIT)
    };
    if gone == WAIT_OBJECT_0 { Ok(()) } else { Err(OperationError::InUse) }
}

impl Holder {
    /// Opens the program, but only when it is still the same one.
    fn open(&self, rights: u32) -> Result<OwnedHandle, OperationError> {
        // SAFETY: a plain call. The handle is ours, so it is closed once, by its owner.
        let process = unsafe {
            let process =
                OpenProcess(windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS(rights), false, self.id)?;
            OwnedHandle::from_raw_handle(process.0)
        };
        let (mut started, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [exited, kernel, user] = &mut other;
        // SAFETY: the handle is open, and all four times live until the call returns.
        unsafe { GetProcessTimes(raw(&process), &mut started, exited, kernel, user) }?;
        if number(started) == self.started { Ok(process) } else { Err(OperationError::NotFound) }
    }
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(handle))
}

fn number(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn holder(found: &RM_PROCESS_INFO) -> Holder {
    let RM_UNIQUE_PROCESS { dwProcessId: id, ProcessStartTime: started } = found.Process;
    let length = found.strAppName.iter().position(|letter| *letter == 0).unwrap_or(found.strAppName.len());
    let kind = found.ApplicationType;
    let has_window = kind == RmMainWindow || kind == RmOtherWindow;
    let is_us = id == std::process::id();
    Holder {
        id,
        started: number(started),
        name: String::from_utf16_lossy(&found.strAppName[..length]),
        can_close: has_window && !is_us,
        // The other kinds are Explorer, services and what Windows cannot run without.
        can_end: (has_window || kind == RmConsole || kind == RmUnknownApp) && !is_us,
    }
}

struct Search {
    id: u32,
    asked: bool,
}

unsafe extern "system" fn ask_window(window: HWND, search: LPARAM) -> BOOL {
    // SAFETY: this is the `Search` that `close` gave, and nothing else uses it meanwhile.
    let search = unsafe { &mut *(search.0 as *mut Search) };
    let mut owner = 0;
    // SAFETY: the window comes from Windows. One that closes meanwhile only makes these calls fail.
    unsafe {
        GetWindowThreadProcessId(window, Some(&raw mut owner));
        if owner == search.id && IsWindowVisible(window).as_bool() {
            search.asked |= PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok();
        }
    }
    true.into()
}

/// A question to the part of Windows that finds out which programs block an update.
struct Session(u32);

impl Session {
    fn start() -> Result<Self, OperationError> {
        let (mut session, mut key) = (0, [0_u16; CCH_RM_SESSION_KEY as usize + 1]);
        // SAFETY: the number and the text, as long as asked for, live until the call returns.
        check(unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) })?;
        Ok(Self(session))
    }

    fn add(&self, files: &[PathBuf]) -> Result<(), OperationError> {
        let texts: Vec<HSTRING> = files.iter().map(PathBuf::as_path).map(Path::as_os_str).map(HSTRING::from).collect();
        let list: Vec<PCWSTR> = texts.iter().map(|text| PCWSTR(text.as_ptr())).collect();
        // SAFETY: the list and the texts it points to live until the call returns.
        check(unsafe { RmRegisterResources(self.0, Some(&list), None, None) })
    }

    fn list(&self) -> Result<Vec<RM_PROCESS_INFO>, OperationError> {
        let mut found = Vec::new();
        for _ in 0..TRIES {
            let (mut needed, mut count, mut reasons) = (0, found.len() as u32, 0);
            let list = (count > 0).then_some(found.as_mut_ptr());
            // SAFETY: the list has room for `count` programs, and all of it lives until the call returns.
            let answer = unsafe { RmGetList(self.0, &mut needed, &mut count, list, &mut reasons) };
            if answer != ERROR_MORE_DATA {
                check(answer)?;
                found.truncate(count as usize);
                return Ok(found);
            }
            found = vec![RM_PROCESS_INFO::default(); needed as usize + 4];
        }
        Err(OperationError::Failed)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the session was started and is ended once.
        let _ = unsafe { RmEndSession(self.0) };
    }
}

fn check(answer: WIN32_ERROR) -> Result<(), OperationError> {
    answer.ok().map_err(OperationError::from)
}

#[cfg(test)]
#[path = "../../tests/unit/security/holders.rs"]
mod tests;
