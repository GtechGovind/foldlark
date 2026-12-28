//! What the app asks Windows as it starts: is a copy running already, and can Windows draw Mica.
//!
//! The first copy owns a named pipe that only the same user can open. A later copy sends what it was
//! asked to do through it, waits for the answer and closes. A pipe ends with its process, also after a crash.

use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::PathBuf,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_ALL, HANDLE},
        Security::{
            ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, InitializeAcl, InitializeSecurityDescriptor,
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl,
            SetSecurityDescriptorOwner,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION},
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
                PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE,
            },
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            SystemParametersInfoW,
        },
    },
    core::{BOOL, Error, HSTRING, w},
};

use super::user::User;

/// After this the new copy opens its own window.
const ANSWER_LIMIT: Duration = Duration::from_secs(1);
/// How long a new copy waits for an old one to save its data and end.
const LEAVE_LIMIT: Duration = Duration::from_secs(3);
/// What is asked, how new the program is, and the longest path Windows knows.
const MAX_MESSAGE: usize = 1 + size_of::<u64>() + 2 * 32_767;
/// Answers: the running copy does it, or it ends so that the newer program can.
const TAKEN: u8 = 1;
const LEAVING: u8 = 2;
/// The first Windows that draws Mica for windows such as ours: Windows 11 22H2.
const MICA_BUILD: u32 = 22_621;

/// What the new copy should do.
pub enum Start {
    /// No other copy runs. Listen for later ones.
    First(Listener),
    /// The running copy took over. Close.
    HandedOver,
    /// Another copy runs but did not answer. Open a window all the same.
    NoAnswer,
}

/// What a start of the program is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Window,
    /// Show this folder.
    Folder(PathBuf),
    /// Show the folder that holds this item, with the item selected.
    Select(PathBuf),
    /// Only be ready in the background.
    Ready,
    /// Bring photos from a camera.
    Import,
}

/// Looks for a running copy of `app` and gives it `ask`. Takes at most one second, or a few when an
/// older copy ends first.
pub fn start_or_hand_over(app: &str, ask: &Ask) -> Start {
    start_as(app, ask, program_date())
}

fn start_as(app: &str, ask: &Ask, date: u64) -> Start {
    let Ok(user) = User::current() else { return Start::NoAnswer };
    let name = user.pipe_name(app);
    if let Ok(pipe) = create_pipe(&name, &user) {
        return Start::First(Listener { pipe, date });
    }
    let message = to_message(ask, date);
    let (answered, wait) = sync_channel(1);
    let pipe_name = name.clone();
    // On its own thread, because a copy that hangs would keep the pipe waiting for ever.
    let asked = thread::Builder::new().name("hand over".into()).spawn(move || {
        if let Ok(answer) = User::current().and_then(|user| send(&pipe_name, &user, &message)) {
            // Nobody listens any more after the limit.
            let _ = answered.send(answer);
        }
    });
    if asked.is_err() {
        return Start::NoAnswer;
    }
    match wait.recv_timeout(ANSWER_LIMIT) {
        Ok(LEAVING) => {
            let started = Instant::now();
            while started.elapsed() < LEAVE_LIMIT {
                if let Ok(pipe) = create_pipe(&name, &user) {
                    return Start::First(Listener { pipe, date });
                }
                thread::sleep(Duration::from_millis(10));
            }
            Start::NoAnswer
        }
        Ok(_) => Start::HandedOver,
        Err(_) => Start::NoAnswer,
    }
}

/// When this program file was made. A copy of the file keeps the date, a newer build has a later one.
fn program_date() -> u64 {
    let made = std::env::current_exe().and_then(std::fs::metadata);
    made.map_or(0, |file| file.last_write_time())
}

/// Whether Windows shows animations. People who do not like them, or get dizzy, turn them off there.
pub fn has_animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows writes one `BOOL` to `on`, which outlives the call.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )
    };
    read.is_err() || on.as_bool()
}

/// Whether Windows can draw Mica behind a window. When the user turned it off, Windows itself draws a plain colour.
pub fn can_draw_mica() -> bool {
    let mut text = [0_u16; 16];
    let mut size = u32::try_from(size_of_val(&text)).unwrap_or_default();
    // SAFETY: Windows writes at most `size` bytes to `text`, and both outlive the call.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let number = String::from_utf16_lossy(text.split(|unit| *unit == 0).next().unwrap_or_default());
    read.is_ok() && number.parse().is_ok_and(|build: u32| build >= MICA_BUILD)
}

/// The first copy's side of the pipe.
pub struct Listener {
    pipe: File,
    /// The date of the program that runs, read at its start. The file may be replaced later.
    date: u64,
}

/// Another copy was started.
pub struct Request {
    pub ask: Ask,
    /// The other copy is a newer program than this one.
    pub newer: bool,
    answer: SyncSender<u8>,
}

impl Request {
    /// Tells the other copy that it can close. Without this it opens its own window.
    pub fn accept(&self) {
        // The other copy may have stopped waiting.
        let _ = self.answer.try_send(TAKEN);
    }

    /// Tells the other copy to wait until this one has ended, and then to start itself.
    pub fn leave(&self) {
        let _ = self.answer.try_send(LEAVING);
    }
}

impl Listener {
    /// Waits for other copies until `on_request` returns false. It never returns by itself, so give it a thread.
    ///
    /// After [`Request::leave`] it returns itself. The other copy starts when it is dropped or the program
    /// ends, so keep it until all data is saved.
    pub fn run(mut self, on_request: &mut dyn FnMut(Request) -> bool) -> Option<Self> {
        while self.connect() {
            let mut goes_on = true;
            if let Some((ask, date)) = self.read() {
                let (answer, wait) = sync_channel(1);
                goes_on = on_request(Request { ask, newer: date > self.date, answer });
                if let Ok(answer) = wait.recv_timeout(ANSWER_LIMIT)
                    && self.pipe.write_all(&[answer]).is_ok()
                {
                    // Waits until the answer was read. An error means the other copy is gone.
                    let _ = self.pipe.sync_all();
                    if answer == LEAVING {
                        return Some(self);
                    }
                }
            }
            // SAFETY: the pipe is open as long as `self`.
            if unsafe { DisconnectNamedPipe(handle(&self.pipe)) }.is_err() || !goes_on {
                return None;
            }
        }
        None
    }

    fn connect(&self) -> bool {
        // SAFETY: the pipe is open as long as `self`, and it was made for calls that wait.
        match unsafe { ConnectNamedPipe(handle(&self.pipe), None) } {
            Ok(()) => true,
            // The other copy was faster. One that is already gone again fails at reading.
            Err(error) => error.code() == ERROR_PIPE_CONNECTED.to_hresult() || is_closing(&error),
        }
    }

    /// `None` when the message makes no sense.
    fn read(&mut self) -> Option<(Ask, u64)> {
        let mut message = vec![0; MAX_MESSAGE];
        // A message that is too long is an error here.
        let size = self.pipe.read(&mut message).ok()?;
        from_message(&message[..size])
    }
}

fn is_closing(error: &Error) -> bool {
    error.code() == windows::Win32::Foundation::ERROR_NO_DATA.to_hresult()
}

fn to_message(ask: &Ask, date: u64) -> Vec<u8> {
    let (kind, path) = match ask {
        Ask::Window => (0, None),
        Ask::Folder(folder) => (1, Some(folder)),
        Ask::Select(item) => (2, Some(item)),
        Ask::Ready => (3, None),
        Ask::Import => (4, None),
    };
    let mut message = vec![kind];
    message.extend(date.to_le_bytes());
    message.extend(path.iter().flat_map(|path| path.as_os_str().encode_wide()).flat_map(u16::to_le_bytes));
    message
}

fn from_message(message: &[u8]) -> Option<(Ask, u64)> {
    let (kind, rest) = message.split_first()?;
    let (date, path) = rest.split_first_chunk()?;
    let (units, odd) = path.as_chunks::<2>();
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let path = PathBuf::from(OsString::from_wide(&units));
    let ask = match (kind, units.is_empty() && odd.is_empty()) {
        (0, true) => Ask::Window,
        (1, false) if odd.is_empty() => Ask::Folder(path),
        (2, false) if odd.is_empty() => Ask::Select(path),
        (3, true) => Ask::Ready,
        (4, true) => Ask::Import,
        _ => return None,
    };
    Some((ask, u64::from_le_bytes(*date)))
}

/// Fails when a pipe with this name exists. Windows decides, so of two copies started together only one wins.
fn create_pipe(name: &str, user: &User) -> io::Result<File> {
    let mut acl = vec![0_u64; (size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() + user.sid.len() * 8).div_ceil(8)];
    let acl_size = u32::try_from(acl.len() * 8).map_err(io::Error::other)?;
    let acl: *mut ACL = acl.as_mut_ptr().cast();
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let access = PSECURITY_DESCRIPTOR((&raw mut descriptor).cast());
    // SAFETY: the list, the descriptor and the user's id outlive every call here, the list has room for one
    // entry, and the handle is new and owned by nobody else.
    unsafe {
        InitializeAcl(acl, acl_size, ACL_REVISION)?;
        AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL.0, user.id())?;
        // 1 is the only version of this structure.
        InitializeSecurityDescriptor(access, 1)?;
        SetSecurityDescriptorDacl(access, true, Some(acl), false)?;
        SetSecurityDescriptorOwner(access, Some(user.id()), false)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: access.0,
            bInheritHandle: BOOL(0),
        };
        let pipe = CreateNamedPipeW(
            &HSTRING::from(name),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            16,
            MAX_MESSAGE as u32,
            0,
            Some(&attributes),
        );
        if pipe.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(pipe.0))
    }
}

/// Sends the message and waits for the answer.
fn send(name: &str, user: &User, message: &[u8]) -> io::Result<u8> {
    let started = Instant::now();
    let mut pipe = loop {
        // The other side may learn who we are, but cannot act as us.
        let options =
            OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name);
        match options {
            Err(error)
                if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed())
                    && started.elapsed() < ANSWER_LIMIT =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            other => break other?,
        }
    };
    // Another user could have made a pipe with this name to swallow our folders.
    if !user.owns(&pipe)? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut server = 0;
    // SAFETY: the pipe is open and `server` outlives the call.
    unsafe {
        if GetNamedPipeServerProcessId(handle(&pipe), &mut server).is_ok() {
            // Lets the running copy come to the front. Without it only its taskbar button blinks.
            let _ = AllowSetForegroundWindow(server);
        }
    }
    pipe.write_all(message)?;
    let mut answer = [0];
    pipe.read_exact(&mut answer)?;
    Ok(answer[0])
}

fn handle(pipe: &File) -> HANDLE {
    HANDLE(pipe.as_raw_handle())
}

#[cfg(test)]
#[path = "../../tests/unit/shell/instance.rs"]
mod tests;
