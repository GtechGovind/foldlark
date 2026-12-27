//! Lets the preview program of another app, such as Office, draw a file into a window that nobody sees, and sends
//! that as a picture.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{RecvTimeoutError, channel},
    time::{Duration, Instant},
};

use backend_system::{operations::shell_path, shell::registry::Key};
use plugin_api::{Reply, shell::Image};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, RECT},
        Graphics::Gdi::{
            CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
        },
        Storage::{
            FileSystem::FILE_ATTRIBUTE_NORMAL,
            Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow},
        },
        System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IStream, STGM_READ, STGM_SHARE_DENY_NONE},
        UI::{
            Shell::{
                IInitializeWithItem, IPreviewHandler, IPreviewHandlerVisuals,
                PropertiesSystem::{IInitializeWithFile, IInitializeWithStream},
                SHCreateStreamOnFileEx,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetClientRect, PW_RENDERFULLCONTENT, SW_SHOWNOACTIVATE, ShowWindow,
                WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::{GUID, HSTRING, IUnknown, Interface, w},
};

use crate::{
    add_ons::parse,
    files::Name,
    kinds::{handler, kinds_of},
    pictures::from_bitmap,
    threads,
    windows_of_others::{answer_for, answer_messages},
};

/// The job of a preview program.
const PREVIEW: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";
/// Office can need many seconds to start for the first time.
const LIMIT: Duration = Duration::from_secs(40);
/// How long it may draw nothing, or go on changing, after it has the file.
const DRAWS_WITHIN: Duration = Duration::from_secs(20);
/// Finished when nothing changed for this long.
const QUIET: Duration = Duration::from_millis(700);
const LOOK: Duration = Duration::from_millis(100);
/// Left of all screens.
const OUT_OF_SIGHT: i32 = -20_000;
const LONGEST: u32 = 4096;

pub fn page(file: PathBuf, width: u32, height: u32, reply: &Reply) -> Result<(), &'static str> {
    if ![width, height].iter().all(|side| (1..=LONGEST).contains(side)) {
        return Err("failed");
    }
    std::fs::symlink_metadata(&file).map_err(|_| "not_found")?;
    let kind = handler(&kinds_of(&file), PREVIEW, &Key::of_classes());
    let class = kind.as_deref().and_then(parse).ok_or("no_preview")?;
    let (sender, images) = channel();
    threads::start("page", move || {
        let ended = draw(&file, &class, (width as i32, height as i32), &|image| sender.send(Ok(image)).is_ok());
        if let Err(code) = ended {
            // Nobody listens any more when it took too long.
            let _ = sender.send(Err(code));
        }
    })?;
    let started = Instant::now();
    let mut found = Err("no_preview");
    // A preview program that hangs holds only its own thread.
    while !reply.is_cancelled() && started.elapsed() < LIMIT {
        match images.recv_timeout(LOOK) {
            Ok(Ok(image)) => {
                reply.part(&image);
                found = Ok(());
            }
            Ok(Err(code)) => return found.or(Err(code)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    found
}

/// Shows the file and gives what is seen each time it changes. Stops when `show` says that nobody wants more.
fn draw(
    file: &Path,
    class: &GUID,
    (width, height): (i32, i32),
    show: &dyn Fn(Image) -> bool,
) -> Result<(), &'static str> {
    let window = Hidden::new(width, height)?;
    // SAFETY: this thread is ready for objects of Windows. It runs in a process of its own, never in ours.
    let object: IUnknown = unsafe { CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER) }.map_err(|_| "no_preview")?;
    open(&object, file)?;
    let preview: IPreviewHandler = object.cast().map_err(|_| "no_preview")?;
    let area = RECT { left: 0, top: 0, right: width, bottom: height };
    if let Ok(looks) = object.cast::<IPreviewHandlerVisuals>() {
        // SAFETY: plain numbers. Some draw black on black without colours, and those that refuse have their own.
        unsafe {
            let _ = looks.SetBackgroundColor(COLORREF(0x00ff_ffff));
            let _ = looks.SetTextColor(COLORREF(0));
        }
    }
    // SAFETY: the window lives longer than the preview, and `area` outlives the calls.
    unsafe { preview.SetWindow(window.0, &area).and_then(|()| preview.DoPreview()) }.map_err(|_| "no_preview")?;

    let (started, mut changed) = (Instant::now(), Instant::now());
    let mut last: Option<Image> = None;
    while started.elapsed() < DRAWS_WITHIN && (last.is_none() || changed.elapsed() < QUIET) {
        answer_for(LOOK);
        let Some(seen) = window.picture().filter(|seen| !is_empty(seen) && last.as_ref() != Some(seen)) else {
            continue;
        };
        last = Some(seen.clone());
        changed = Instant::now();
        if !show(seen) {
            break;
        }
    }
    // SAFETY: as above. An error means that it is gone already.
    let _ = unsafe { preview.Unload() };
    answer_messages();
    Ok(())
}

/// Gives the file to the preview program in the first way that it knows, for reading only.
fn open(object: &IUnknown, file: &Path) -> Result<(), &'static str> {
    let file = shell_path(file).map_err(|_| "not_found")?;
    let name = HSTRING::from(file.as_path());
    let how = STGM_READ.0 | STGM_SHARE_DENY_NONE.0;
    // SAFETY: all texts and objects live through the calls.
    unsafe {
        if let Ok(with) = object.cast::<IInitializeWithStream>() {
            let stream = SHCreateStreamOnFileEx(&name, how, FILE_ATTRIBUTE_NORMAL.0, false, None::<&IStream>);
            let stream = stream.map_err(|error| crate::reason(&error))?;
            if with.Initialize(&stream, STGM_READ.0).is_ok() {
                return Ok(());
            }
        }
        // Windows' own folder for fonts, for one, has no items of this kind.
        if let Ok(with) = object.cast::<IInitializeWithItem>() {
            let item = Name::of(&file).and_then(|name| name.item());
            if item.is_ok_and(|item| with.Initialize(&item, STGM_READ.0).is_ok()) {
                return Ok(());
            }
        }
        let with: IInitializeWithFile = object.cast().map_err(|_| "no_preview")?;
        with.Initialize(&name, STGM_READ.0).map_err(|_| "no_preview")
    }
}

/// Nothing was drawn yet.
fn is_empty(image: &Image) -> bool {
    let pixels = image.rgba.as_chunks::<4>().0;
    pixels.iter().all(|pixel| *pixel == pixels[0])
}

/// A window for the preview program. It never gets the keyboard, and is on no screen and not in the taskbar.
struct Hidden(HWND);

impl Hidden {
    fn new(width: i32, height: i32) -> Result<Self, &'static str> {
        let (more, style) = (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP | WS_CLIPCHILDREN);
        let at = OUT_OF_SIGHT;
        // SAFETY: the class is one that Windows always has. Windows draws only windows that are shown.
        unsafe {
            let window =
                CreateWindowExW(more, w!("STATIC"), None, style, at, at, width, height, None, None, None, None)
                    .map_err(|_| "no_window")?;
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Ok(Self(window))
        }
    }

    /// What is in it now, also what windows of other programs drew inside.
    fn picture(&self) -> Option<Image> {
        let mut area = RECT::default();
        // SAFETY: the window is ours. Everything made here is freed here, and the picture is not in use any more
        // when it is read.
        unsafe {
            GetClientRect(self.0, &mut area).ok()?;
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, area.right, area.bottom);
            ReleaseDC(None, screen);
            let before = SelectObject(memory, bitmap.into());
            let is_drawn = PrintWindow(self.0, memory, PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT));
            SelectObject(memory, before);
            let image = is_drawn.as_bool().then(|| from_bitmap(bitmap, LONGEST as i32)).flatten();
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            let mut image = image?;
            // A window is never see-through, whatever Windows left in the fourth byte.
            image.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = u8::MAX);
            Some(image)
        }
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: made by this thread, and nobody uses it any more.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[cfg(test)]
#[path = "../tests/unit/page.rs"]
mod tests;
