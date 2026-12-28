//! Which window is in front.

use windows::Win32::{
    Foundation::HWND,
    System::Threading::GetCurrentProcessId,
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

/// Our window, when it is the one in front, so that a window of Windows comes up over it.
pub(crate) fn front_window() -> Option<HWND> {
    let mut process = 0;
    // SAFETY: only reads which window is in front, and whose it is.
    unsafe {
        let window = GetForegroundWindow();
        GetWindowThreadProcessId(window, Some(&mut process));
        (process == GetCurrentProcessId()).then_some(window)
    }
}
