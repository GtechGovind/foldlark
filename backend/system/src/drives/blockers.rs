//! Which programs have a file or folder open on a drive.
//!
//! Windows has no question for a whole drive, so this looks at the open files of every program of this user.

use std::{
    collections::HashMap,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::null_mut,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{
        Foundation::{DUPLICATE_HANDLE_OPTIONS, DuplicateHandle, HANDLE, STATUS_INFO_LENGTH_MISMATCH},
        Storage::FileSystem::{FILE_TYPE_DISK, GetFileType, GetFinalPathNameByHandleW, VOLUME_NAME_NT},
        System::Threading::{
            GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    core::PWSTR,
};

use super::device::open_folder_of;

/// `SystemExtendedHandleInformation`: every open handle with its program.
const ALL_HANDLES: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(64);
/// A pipe that waits for its other end never answers. After this long another thread goes on behind it.
const STUCK: Duration = Duration::from_millis(200);
const MOST_THREADS: usize = 8;
const LIMIT: Duration = Duration::from_secs(4);

/// One open handle, as Windows writes it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Open {
    object: usize,
    process: usize,
    handle: usize,
    access: u32,
    trace: u16,
    kind: u16,
    attributes: u32,
    reserved: u32,
}

/// Their names, each once and sorted. Empty when no program of this user is in the way.
pub fn blockers(device: &str) -> Vec<String> {
    let Some((drive, kind)) = place_and_kind(device) else { return Vec::new() };
    let own = std::process::id() as usize;
    let files = all_handles().into_iter().filter(|open| open.kind == kind && open.process != own).collect();
    let mut names: Vec<String> = who_uses(files, drive).into_iter().filter_map(program).collect();
    names.sort();
    names.dedup();
    names
}

/// How Windows itself calls the drive, and its number for the kind "file".
fn place_and_kind(device: &str) -> Option<(String, u16)> {
    let folder = open_folder_of(device).ok()?;
    let handle = HANDLE(folder.as_raw_handle());
    let mut place = path_of(handle)?;
    if !place.ends_with('\\') {
        place.push('\\');
    }
    let own = std::process::id() as usize;
    let is_this = |open: &Open| open.process == own && open.handle == handle.0 as usize;
    Some((place, all_handles().into_iter().find(is_this)?.kind))
}

fn all_handles() -> Vec<Open> {
    let mut room: Vec<u64> = vec![0; 1 << 19];
    loop {
        let size = size_of_val(room.as_slice()) as u32;
        // SAFETY: the buffer is as long as said.
        let result = unsafe { NtQuerySystemInformation(ALL_HANDLES, room.as_mut_ptr().cast(), size, null_mut()) };
        if result == STATUS_INFO_LENGTH_MISMATCH && room.len() < 1 << 26 {
            room = vec![0; room.len() * 2];
            continue;
        }
        if result.is_err() {
            return Vec::new();
        }
        // The count and an empty number come first.
        let most = (room.len() - 2) * size_of::<u64>() / size_of::<Open>();
        let count = (room[0] as usize).min(most);
        // SAFETY: Windows wrote this many entries there. They are plain numbers, and the buffer is aligned for them.
        return unsafe { std::slice::from_raw_parts(room.as_ptr().add(2).cast::<Open>(), count) }.to_vec();
    }
}

struct Search {
    files: Vec<Open>,
    drive: String,
    next: AtomicUsize,
    found: Mutex<Vec<u32>>,
}

fn who_uses(files: Vec<Open>, drive: String) -> Vec<u32> {
    let search = Arc::new(Search { files, drive, next: AtomicUsize::new(0), found: Mutex::default() });
    let started = Instant::now();
    for _ in 0..MOST_THREADS {
        let shared = search.clone();
        // Nobody joins it. One that is stuck ends when the pipe does.
        let Ok(worker) = thread::Builder::new().name("who uses it".into()).spawn(move || look(&shared)) else { break };
        let mut last = usize::MAX;
        loop {
            let now = search.next.load(Ordering::Relaxed);
            if worker.is_finished() || now == last || started.elapsed() > LIMIT {
                break;
            }
            last = now;
            let waited = Instant::now();
            while !worker.is_finished() && waited.elapsed() < STUCK {
                thread::sleep(Duration::from_millis(5));
            }
        }
        if worker.is_finished() || started.elapsed() > LIMIT {
            break;
        }
    }
    let mut found = std::mem::take(&mut *search.found.lock().unwrap_or_else(PoisonError::into_inner));
    found.sort_unstable();
    found.dedup();
    found
}

fn look(search: &Search) {
    let mut programs: HashMap<usize, Option<OwnedHandle>> = HashMap::new();
    while let Some(open) = search.files.get(search.next.fetch_add(1, Ordering::Relaxed)) {
        let program = programs.entry(open.process).or_insert_with(|| open_program(open.process, true));
        let Some(program) = program else { continue };
        if copy_of(program, open.handle).and_then(|file| disk_path(&file)).is_some_and(|path| {
            path.len() >= search.drive.len()
                && path.is_char_boundary(search.drive.len())
                && path[..search.drive.len()].eq_ignore_ascii_case(&search.drive)
        }) {
            search.found.lock().unwrap_or_else(PoisonError::into_inner).push(open.process as u32);
        }
    }
}

/// `None` for programs of Windows itself and of other users.
fn open_program(id: usize, to_copy: bool) -> Option<OwnedHandle> {
    let access = if to_copy { PROCESS_DUP_HANDLE } else { PROCESS_QUERY_LIMITED_INFORMATION };
    // SAFETY: the new handle has no other owner.
    unsafe { Some(OwnedHandle::from_raw_handle(OpenProcess(access, false, id as u32).ok()?.0)) }
}

/// Our own handle to the same open file. It cannot read or write.
fn copy_of(program: &OwnedHandle, handle: usize) -> Option<OwnedHandle> {
    let mut copy = HANDLE(null_mut());
    // SAFETY: the program is open and the copy has no other owner. A handle closed meanwhile only makes it fail.
    unsafe {
        let from = HANDLE(program.as_raw_handle());
        let handle = HANDLE(handle as *mut _);
        DuplicateHandle(from, handle, GetCurrentProcess(), &raw mut copy, 0, false, DUPLICATE_HANDLE_OPTIONS(0))
            .ok()?;
        Some(OwnedHandle::from_raw_handle(copy.0))
    }
}

fn disk_path(file: &OwnedHandle) -> Option<String> {
    let file = HANDLE(file.as_raw_handle());
    // SAFETY: the handle is open.
    (unsafe { GetFileType(file) } == FILE_TYPE_DISK).then(|| path_of(file)).flatten()
}

fn path_of(file: HANDLE) -> Option<String> {
    let mut path = [0; 1024];
    // SAFETY: the buffer is passed with its length.
    let length = unsafe { GetFinalPathNameByHandleW(file, &mut path, VOLUME_NAME_NT) } as usize;
    // A longer one is on the same drive all the same, but Windows writes nothing then.
    (length != 0 && length < path.len()).then(|| String::from_utf16_lossy(&path[..length]))
}

/// Such as "notepad".
fn program(id: u32) -> Option<String> {
    let process = open_program(id as usize, false)?;
    let mut path = [0; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer is as long as said, and the handle is open.
    unsafe {
        let process = HANDLE(process.as_raw_handle());
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &raw mut length).ok()?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned())
}
