//! One message in the corner of the screen, for when none of our windows is in front.

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE,
                NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
                IDI_APPLICATION, LoadIconW, MSG, PostQuitMessage, RegisterClassW, SetTimer, WINDOW_EX_STYLE,
                WINDOW_STYLE, WM_APP, WM_TIMER, WNDCLASSW,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::ShellError;

/// Windows tells about the message with this.
const HEARD: u32 = WM_APP + 1;
/// Windows does not always say that a message is gone. Then its icon goes after this many milliseconds.
const LONGEST: u32 = 20_000;
/// The number of the app's own icon in the program file.
const OUR_ICON: usize = 1;

/// Shows `title` and `text` and returns when they are gone. True when the user clicked on them.
///
/// Windows decides whether it makes a sound, and keeps quiet when the user wants no messages.
pub fn show_notice(title: &str, text: &str) -> Result<bool, ShellError> {
    let class = w!("UndofoldNotice");
    let mut icon = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        uID: 1,
        uFlags: NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: HEARD,
        dwInfoFlags: NIIF_RESPECT_QUIET_TIME,
        ..Default::default()
    };
    fill(&mut icon.szInfoTitle, title);
    fill(&mut icon.szInfo, text);
    fill(&mut icon.szTip, title);
    // SAFETY: the window belongs to this thread, is never shown and ends here. All data outlives its calls, and
    // `heard` has the form that Windows expects.
    unsafe {
        let program: HINSTANCE = GetModuleHandleW(PCWSTR::null())?.into();
        // It fails when an earlier message made it, and then that one is used.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(heard),
            hInstance: program,
            lpszClassName: class,
            ..Default::default()
        });
        let (extra, style) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
        let name = HSTRING::from(title);
        let window =
            CreateWindowExW(extra, class, &name, style, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(program), None)?;
        icon.hWnd = window;
        icon.hIcon = LoadIconW(Some(program), PCWSTR(OUR_ICON as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();
        if !Shell_NotifyIconW(NIM_ADD, &icon).as_bool() {
            let _ = DestroyWindow(window);
            return Err(ShellError::Failed);
        }
        SetTimer(Some(window), 1, LONGEST, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &icon);
        let _ = DestroyWindow(window);
        Ok(message.wParam.0 == 1)
    }
}

unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let end = match (message, l.0 as u32) {
        (HEARD, NIN_BALLOONUSERCLICK) => Some(1),
        (HEARD, NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT) | (WM_TIMER, _) => Some(0),
        _ => None,
    };
    // SAFETY: plain calls with what Windows gave us. They touch only this thread.
    unsafe {
        match end {
            Some(clicked) => PostQuitMessage(clicked),
            None => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
}

/// Copies as much of `text` as fits, with a zero at the end.
fn fill(place: &mut [u16], text: &str) {
    let mut at = 0;
    for letter in text.chars() {
        if at + letter.len_utf16() >= place.len() {
            break;
        }
        at += letter.encode_utf16(&mut place[at..]).len();
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/notice.rs"]
mod tests;
