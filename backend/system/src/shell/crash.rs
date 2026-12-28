//! Writes a short report when the app crashes. Nothing in it comes from the user.

use std::{
    cell::Cell,
    ffi::c_void,
    fmt::Write as _,
    mem::size_of,
    panic::{self, PanicHookInfo},
    path::Path,
    sync::OnceLock,
    time::Duration,
};

use backend_core::logs::{
    self,
    crash::{Cause, Crash, NEW, fixed, made},
    events,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_WRITE},
        Storage::FileSystem::{CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, WriteFile},
        System::{
            Diagnostics::Debug::{EXCEPTION_POINTERS, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter},
            LibraryLoader::GetModuleHandleW,
            ProcessStatus::{GetModuleInformation, MODULEINFO},
            Threading::GetCurrentProcess,
        },
    },
    core::HSTRING,
};

/// `EXCEPTION_CONTINUE_SEARCH`: Windows goes on as it would without us.
const GO_ON: i32 = 0;
const MOST_PLACES: usize = 48;

struct Watched {
    file: HSTRING,
    version: &'static str,
    /// Where our program is in memory.
    program: std::ops::Range<usize>,
}

static WATCHED: OnceLock<Watched> = OnceLock::new();

/// From now on a crash leaves a report in `folder`. Call it once, at the start of the program.
pub fn watch_crashes(folder: &Path, version: &'static str) {
    let watched = Watched { file: HSTRING::from(folder.join(NEW).as_path()), version, program: program() };
    if WATCHED.set(watched).is_err() {
        return;
    }
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        write_panic(panic);
        before(panic);
    }));
    // SAFETY: the function lives as long as the program.
    unsafe { SetUnhandledExceptionFilter(Some(ended_by_windows)) };
}

fn program() -> std::ops::Range<usize> {
    let mut info = MODULEINFO::default();
    // SAFETY: Windows writes one structure of the size it is told, about a module that stays.
    let read = unsafe {
        GetModuleHandleW(None)
            .and_then(|own| GetModuleInformation(GetCurrentProcess(), own, &mut info, size_of::<MODULEINFO>() as u32))
    };
    let start = info.lpBaseOfDll as usize;
    // Without it, every place is "outside".
    if read.is_ok() { start..start + info.SizeOfImage as usize } else { 0..0 }
}

thread_local! {
    /// A panic that cannot leave its function brings a second one, which knows nothing of the reason.
    static HAS_REPORT: Cell<bool> = const { Cell::new(false) };
}

fn write_panic(panic: &PanicHookInfo) {
    if HAS_REPORT.replace(true) {
        return;
    }
    let payload = panic.payload();
    let message = match (payload.downcast_ref::<&'static str>(), payload.downcast_ref::<String>()) {
        (Some(message), _) => fixed(message),
        (None, Some(message)) => made(message),
        (None, None) => made(""),
    };
    let (file, line) = panic.location().map_or(("", 0), |place| (place.file(), place.line()));
    let mut places = [std::ptr::null_mut::<c_void>(); MOST_PLACES];
    // SAFETY: Windows writes at most as many places as there is room for.
    let count = unsafe { RtlCaptureStackBackTrace(1, &mut places, None) };
    write(Cause::Panic { message, file, line }, &places[..usize::from(count)]);
    logs::note(events::APP_CRASH);
    logs::flush(Duration::from_millis(200));
}

/// Runs in a program that is broken. It takes no memory and no lock.
unsafe extern "system" fn ended_by_windows(pointers: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows gives a valid description while this function runs.
    let record = unsafe { pointers.as_ref().and_then(|pointers| pointers.ExceptionRecord.as_ref()) };
    if let Some(record) = record {
        write(Cause::Windows { code: record.ExceptionCode.0.cast_unsigned() }, &[record.ExceptionAddress]);
    }
    GO_ON
}

fn write(cause: Cause, places: &[*mut c_void]) {
    let Some(watched) = WATCHED.get() else { return };
    let mut stack = [None; MOST_PLACES];
    for (place, found) in stack.iter_mut().zip(places) {
        let at = found.addr();
        *place = watched.program.contains(&at).then(|| at - watched.program.start);
    }
    let mut text = Text { bytes: [0; 4096], used: 0 };
    let crash = Crash { version: watched.version, cause, stack: &stack[..places.len().min(MOST_PLACES)] };
    // What does not fit is left out.
    let _ = write!(text, "{crash}");
    // SAFETY: the name ends with a zero and the bytes outlive the call.
    unsafe {
        let file = CreateFileW(
            &watched.file,
            GENERIC_WRITE.0,
            FILE_SHARE_READ,
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        );
        if let Ok(file) = file {
            // Nothing can be done when the disk is full.
            let _ = WriteFile(file, Some(&text.bytes[..text.used]), None, None);
            let _ = CloseHandle(file);
        }
    }
}

/// Text in memory that is there already.
struct Text {
    bytes: [u8; 4096],
    used: usize,
}

impl std::fmt::Write for Text {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let room = self.bytes.get_mut(self.used..self.used + text.len()).ok_or(std::fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.used += text.len();
        Ok(())
    }
}
