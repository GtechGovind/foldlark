//! Finds the Open and Save windows of Windows and tells them to show a folder.
//!
//! This does what a person can do: it clicks beside the path at the top, writes the folder there and presses Enter in
//! that field. It only uses window messages that Windows itself carries over to another program.
//!
//! The field for the file name and the main button would work without the click, but not safely: a Save window then
//! may save the file at once. So neither of them is ever touched, and no message goes to the window as a whole.

use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WPARAM},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::{
            Input::KeyboardAndMouse::VK_RETURN,
            WindowsAndMessaging::{
                EnumChildWindows, GetClassNameW, GetClientRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
                PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETTEXT, WM_GETTEXTLENGTH, WM_KEYDOWN,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_SETTEXT,
            },
        },
    },
    core::BOOL,
};

/// A program that hangs gets no more time than this for one message, in milliseconds.
const PATIENCE: u32 = 1000;
/// How long the field at the top may take to appear after the click.
const FIELD_LIMIT: Duration = Duration::from_millis(500);
/// How often we click. A window that just changes its path misses a click.
const CLICKS: usize = 4;
/// No path is longer.
const LONGEST: usize = 32_768;
/// How far from the right end the click goes, in pixels. The path begins at the left, and some space stays free.
const FROM_THE_END: i32 = 4;

/// An Open or Save window of another program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub window: HWND,
    /// The strip at the top with the path.
    address: HWND,
}

// Only numbers that Windows checks at every use, on any thread.
// SAFETY: a window handle belongs to the whole session and not to a thread.
unsafe impl Send for Dialog {}

/// Whether `window` could be one. It may still be putting itself together.
pub fn is_candidate(window: HWND) -> bool {
    // The class of all windows that Windows makes from a description.
    class(window) == "#32770"
}

impl Dialog {
    /// `None` when it is another kind of window, or of a program with admin rights, which we cannot reach.
    pub fn find(window: HWND) -> Option<Self> {
        let parts = below(window);
        parts.iter().find(|part| class(**part) == "SHELLDLL_DefView")?;
        let address = *parts.iter().find(|part| class(**part) == "Address Band Root" && is_visible(**part))?;
        may_reach(window).then_some(Self { window, address })
    }

    /// Shows `folder`. When the window does not play along, it stays where it is.
    pub fn show(&self, folder: &Path) {
        let mut wanted: Vec<u16> = folder.as_os_str().encode_wide().collect();
        // With the stroke at the end it is never taken for a file.
        if wanted.last() != Some(&u16::from(b'\\')) {
            wanted.push(u16::from(b'\\'));
        }
        let Some(field) = self.open_field() else { return };
        let text: Vec<u16> = wanted.iter().copied().chain([0]).collect();
        send(field, WM_SETTEXT, 0, text.as_ptr() as isize);
        // The user may be typing there too.
        if text_of(field).as_ref() == Some(&wanted) {
            // Right to the field. Enter for the whole window would press its main button.
            send(field, WM_KEYDOWN, VK_RETURN.0.into(), 1);
        }
    }

    /// Clicks on the free space behind the path, which turns it into a field.
    fn open_field(&self) -> Option<HWND> {
        self.field().or_else(|| (0..CLICKS).find_map(|_| self.click_path()))
    }

    fn click_path(&self) -> Option<HWND> {
        let limit = Instant::now() + FIELD_LIMIT;
        self.click();
        while Instant::now() < limit {
            thread::sleep(Duration::from_millis(15));
            if let Some(field) = self.field() {
                return Some(field);
            }
        }
        None
    }

    /// `None` when there is no path to click on at the moment.
    fn click(&self) -> Option<()> {
        let path = below(self.address).into_iter().find(|part| {
            // The other small bars in there have no path.
            class(*part) == "ToolbarWindow32"
                && is_visible(*part)
                && text_of(*part).is_some_and(|text| !text.is_empty())
        })?;
        let mut area = RECT::default();
        // SAFETY: `area` is a local, and the messages hold only numbers. A window that is gone gives an error.
        unsafe {
            GetClientRect(path, &raw mut area).ok()?;
            let at = LPARAM(((area.bottom / 2) << 16 | (area.right - FROM_THE_END).max(0)) as isize);
            PostMessageW(Some(path), WM_LBUTTONDOWN, WPARAM(1), at).ok()?;
            PostMessageW(Some(path), WM_LBUTTONUP, WPARAM(0), at).ok()
        }
    }

    fn field(&self) -> Option<HWND> {
        below(self.address).into_iter().find(|part| class(*part) == "Edit" && is_visible(*part))
    }

    pub fn is_open(&self) -> bool {
        // SAFETY: any number is allowed here.
        unsafe { IsWindow(Some(self.window)).as_bool() && is_visible(self.window) }
    }
}

/// `None` when the window is gone or hangs.
fn text_of(window: HWND) -> Option<Vec<u16>> {
    let length = send(window, WM_GETTEXTLENGTH, 0, 0)?.min(LONGEST);
    let mut text = vec![0; length + 1];
    let copied = send(window, WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
    text.truncate(copied.min(length));
    Some(text)
}

/// Only for messages with numbers, or with a text that Windows copies and a buffer that fits.
fn send(to: HWND, message: u32, first: usize, second: isize) -> Option<usize> {
    let mut answer = 0;
    let to_answer = Some(&raw mut answer);
    // SAFETY: the callers above send numbers, or a buffer of ours with the size we say. It outlives the call, also
    // after the time limit, because Windows works with a copy of it.
    let sent = unsafe {
        SendMessageTimeoutW(to, message, WPARAM(first), LPARAM(second), SMTO_ABORTIFHUNG, PATIENCE, to_answer)
    };
    (sent.0 != 0).then_some(answer)
}

/// All windows inside this one.
fn below(window: HWND) -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, all: LPARAM) -> BOOL {
        // SAFETY: the address of the list below, which nobody else uses during the search.
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the list outlives the call.
    let _ = unsafe { EnumChildWindows(Some(window), Some(add), LPARAM((&raw mut all) as isize)) };
    all
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: any number is allowed here.
    unsafe { IsWindowVisible(window).as_bool() }
}

fn class(window: HWND) -> String {
    let mut name = [0; 64];
    // SAFETY: any number is allowed as a window, and the buffer says its own size.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// Windows drops our messages to a program with admin rights, unless we have them too. A button that does nothing would
/// only annoy.
fn may_reach(window: HWND) -> bool {
    let mut program = 0;
    // SAFETY: the pointer is to a local, and the handle is closed once. The second one needs no closing.
    unsafe {
        GetWindowThreadProcessId(window, Some(&raw mut program));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program) else { return false };
        let has_rights = has_admin_rights(process);
        let _ = CloseHandle(process);
        has_rights == Some(false) || has_rights.is_some() && has_admin_rights(GetCurrentProcess()) == Some(true)
    }
}

/// `None` when Windows does not tell.
fn has_admin_rights(process: HANDLE) -> Option<bool> {
    let (mut token, mut elevation, mut size) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
    // SAFETY: the pointers are to locals, the size is that of the value, and the handle is closed once.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &raw mut token).ok()?;
        let known = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &raw mut size,
        );
        let _ = CloseHandle(token);
        known.ok()?;
    }
    Some(elevation.TokenIsElevated != 0)
}
