//! The small button below an Open or Save window, and the list of folders it opens.

use std::{cell::Cell, os::windows::ffi::OsStrExt, path::PathBuf};

use plugin_api::dialogs::DialogWords;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                CreateFontIndirectW, DeleteObject, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HFONT,
                MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ReleaseDC, SelectObject,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi},
            Input::KeyboardAndMouse::{MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
            WindowsAndMessaging::{
                AppendMenuW, BN_CLICKED, BS_PUSHBUTTON, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, GetWindowRect, HMENU, HWND_TOPMOST, MF_GRAYED, MF_STRING, NONCLIENTMETRICSW,
                RegisterClassW, SPI_GETNONCLIENTMETRICS, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW,
                SetForegroundWindow, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
                TrackPopupMenuEx, WINDOW_STYLE, WM_COMMAND, WM_HOTKEY, WM_SETFONT, WNDCLASSW, WS_CHILD,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

/// Free in all Open and Save windows of Windows. It is ours only while such a window is in front.
const KEY: u32 = b'G' as u32;
const HOTKEY: i32 = 1;
/// Around the text of the button and between it and the window, at 96 dots per inch.
const PADDING: (i32, i32) = (14, 7);
const GAP: i32 = 6;

thread_local! {
    /// Set by a click or by the keys, and taken by [`Bar::was_pressed`].
    static PRESSED: Cell<bool> = const { Cell::new(false) };
}

/// Hidden until [`Bar::stand_by`]. Belongs to the thread that made it.
pub struct Bar {
    window: HWND,
    button: HWND,
    label: HSTRING,
    empty: HSTRING,
    font: HFONT,
    dpi: u32,
    has_keys: bool,
}

impl Bar {
    pub fn new(words: &DialogWords) -> windows::core::Result<Self> {
        let label = HSTRING::from(&words.button);
        // SAFETY: the class and its procedure stay for the life of the program. All texts end with a zero and
        // outlive the calls. The windows are closed in `drop`.
        unsafe {
            let program = GetModuleHandleW(None)?.into();
            let name = w!("UndofoldDialogHelper");
            let class =
                WNDCLASSW { lpfnWndProc: Some(heard), hInstance: program, lpszClassName: name, ..Default::default() };
            // An error means that it is there from the last time.
            RegisterClassW(&raw const class);
            let window = CreateWindowExW(
                // It never takes the keyboard away from the window it stands by, and is not in the taskbar.
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                name,
                &label,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(program),
                None,
            )?;
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_PUSHBUTTON as u32);
            let button = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                &label,
                style,
                0,
                0,
                0,
                0,
                Some(window),
                None,
                None,
                None,
            )
            .inspect_err(|_| _ = DestroyWindow(window))?;
            let empty = HSTRING::from(&words.empty);
            Ok(Self { window, button, label, empty, font: HFONT::default(), dpi: 0, has_keys: false })
        }
    }

    /// Shows the button below `dialog`, or above it when there is no room, and never on top of it if it can.
    pub fn stand_by(&mut self, dialog: HWND) {
        let Some((frame, screen)) = place_of(dialog) else { return self.hide() };
        // SAFETY: the windows are ours, or a number that Windows checks.
        unsafe {
            let size = self.fit(GetDpiForWindow(dialog).max(96));
            let gap = GAP * self.dpi as i32 / 96;
            let below = frame.bottom + gap;
            let above = frame.top - gap - size.cy;
            let top = if below + size.cy <= screen.bottom {
                below
            } else if above >= screen.top {
                above
            } else {
                // It fills the screen. Its title has room.
                frame.top.max(screen.top)
            };
            let is_covering = top == frame.top.max(screen.top);
            let left = if is_covering { (frame.left + frame.right - size.cx) / 2 } else { frame.left };
            let left = left.min(screen.right - size.cx).max(screen.left);
            let _ = SetWindowPos(self.button, None, 0, 0, size.cx, size.cy, SWP_NOACTIVATE);
            let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), left, top, size.cx, size.cy, how);
            // Another program may hold these keys. The button works without them.
            self.has_keys =
                self.has_keys || RegisterHotKey(Some(self.window), HOTKEY, MOD_CONTROL | MOD_NOREPEAT, KEY).is_ok();
        }
    }

    pub fn hide(&mut self) {
        // SAFETY: the window is ours.
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
            if std::mem::take(&mut self.has_keys) {
                let _ = UnregisterHotKey(Some(self.window), HOTKEY);
            }
        }
        PRESSED.set(false);
    }

    pub fn was_pressed(&self) -> bool {
        PRESSED.take()
    }

    /// Lets the user choose one of `folders`. Waits for that, while windows go on being drawn.
    pub fn choose(&self, folders: Vec<PathBuf>) -> Option<PathBuf> {
        // SAFETY: the menu is ours and is closed once. All texts end with a zero and outlive the calls.
        let chosen = unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (number, folder) in folders.iter().enumerate() {
                let _ = AppendMenuW(menu, MF_STRING, number + 1, PCWSTR(line(folder).as_ptr()));
            }
            if folders.is_empty() {
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &self.empty);
            }
            let chosen = self.track(menu);
            let _ = DestroyMenu(menu);
            chosen
        };
        folders.into_iter().nth(chosen.checked_sub(1)?)
    }

    /// The number of the line that was chosen, or 0.
    unsafe fn track(&self, menu: HMENU) -> usize {
        let mut place = RECT::default();
        // SAFETY: the window and the menu are ours, and `place` is a local.
        unsafe {
            let _ = GetWindowRect(self.window, &raw mut place);
            // Otherwise a click beside the menu would not close it. Windows allows it after a click or key for us.
            let _ = SetForegroundWindow(self.window);
            // Windows opens it upwards when there is no room below.
            let how = TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenuEx(menu, how.0, place.left, place.top, self.window, None);
            usize::try_from(chosen.0).unwrap_or(0)
        }
    }

    /// Makes the letters as large as those of Windows on that screen. Returns how large the button is then.
    unsafe fn fit(&mut self, dpi: u32) -> SIZE {
        let mut text = SIZE::default();
        // SAFETY: the pointers are to locals with the sizes we say. The old font is not in use any more when it is
        // deleted, and the drawing context is given back.
        unsafe {
            if dpi != self.dpi {
                let mut metrics =
                    NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
                let size = metrics.cbSize;
                let to = Some((&raw mut metrics).cast());
                // Without it the font is the one of old Windows, which can be read as well.
                let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, size, to, 0, dpi);
                let old = std::mem::replace(&mut self.font, CreateFontIndirectW(&raw const metrics.lfMessageFont));
                SendMessageW(self.button, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
                let _ = DeleteObject(old.into());
                self.dpi = dpi;
            }
            let context = GetDC(Some(self.button));
            let before = SelectObject(context, self.font.into());
            let _ = GetTextExtentPoint32W(context, &self.label, &raw mut text);
            SelectObject(context, before);
            ReleaseDC(Some(self.button), context);
        }
        let scale = dpi as i32;
        SIZE { cx: text.cx + 2 * PADDING.0 * scale / 96, cy: text.cy + 2 * PADDING.1 * scale / 96 }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        self.hide();
        // SAFETY: both are ours, and nobody uses them after this.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteObject(self.font.into());
        }
    }
}

/// The frame that the user sees, without its shadow, and the part of its screen that is free.
fn place_of(window: HWND) -> Option<(RECT, RECT)> {
    let mut frame = RECT::default();
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the pointers are to locals with the sizes we say.
    unsafe {
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size)
            .or_else(|_| GetWindowRect(window, &raw mut frame))
            .ok()?;
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &raw mut screen).ok().ok()?;
    }
    Some((frame, screen.rcWork))
}

/// The name of a folder, and behind it where it is. A `&` would underline the next letter.
fn line(folder: &std::path::Path) -> Vec<u16> {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let inside = folder.parent().map(std::path::Path::as_os_str).unwrap_or_default();
    let mut line = Vec::new();
    for unit in name.encode_wide().chain([u16::from(b'\t')]).chain(inside.encode_wide()) {
        line.push(unit);
        if unit == u16::from(b'&') {
            line.push(unit);
        }
    }
    line.push(0);
    line
}

unsafe extern "system" fn heard(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        WM_COMMAND if (first.0 >> 16) as u32 == BN_CLICKED => PRESSED.set(true),
        WM_HOTKEY => PRESSED.set(true),
        // SAFETY: the values are passed on as they came.
        _ => return unsafe { DefWindowProcW(window, message, first, second) },
    }
    LRESULT(0)
}

#[cfg(test)]
#[path = "../tests/unit/bar.rs"]
mod tests;
