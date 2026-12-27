//! What the app asks Windows as it starts: is a copy running already, and can Windows draw Mica.
//!
//! The first copy owns a named pipe that only the same user can open. A later copy sends its
//! folder through it, waits for the answer and closes.

use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Path, PathBuf},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_ALL, HANDLE},
        Security::{
            ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, EqualSid, GetKernelObjectSecurity,
            GetLengthSid, GetSecurityDescriptorOwner, GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
            SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER,
            TokenSessionId, TokenUser,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION},
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
                PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE,
            },
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            SystemParametersInfoW,
        },
    },
    core::{BOOL, Error, HSTRING, w},
};

/// After this the new copy opens its own window.
const ANSWER_LIMIT: Duration = Duration::from_secs(1);
/// The longest path Windows knows, in bytes, and one byte that says whether there is a path.
const MAX_MESSAGE: usize = 2 * 32_767 + 1;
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

/// Looks for a running copy of `app` and gives it `folder`. Takes at most one second.
pub fn start_or_hand_over(app: &str, folder: Option<&Path>) -> Start {
    let Ok(user) = User::current() else { return Start::NoAnswer };
    let name = user.pipe_name(app);
    if let Ok(pipe) = create_pipe(&name, &user) {
        return Start::First(Listener { pipe });
    }
    let message = to_message(folder);
    let (answered, wait) = sync_channel(1);
    // On its own thread, because a copy that hangs would keep the pipe waiting for ever.
    let asked = thread::Builder::new().name("hand over".into()).spawn(move || {
        if send(&name, &user, &message).is_ok() {
            // Nobody listens any more after the limit.
            let _ = answered.send(());
        }
    });
    if asked.is_ok() && wait.recv_timeout(ANSWER_LIMIT).is_ok() { Start::HandedOver } else { Start::NoAnswer }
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
}

/// Another copy was started.
pub struct Request {
    /// `None` when it was started without a folder.
    pub folder: Option<PathBuf>,
    answer: SyncSender<()>,
}

impl Request {
    /// Tells the other copy that it can close. Without this it opens its own window.
    pub fn accept(&self) {
        // The other copy may have stopped waiting.
        let _ = self.answer.try_send(());
    }
}

impl Listener {
    /// Waits for other copies until `on_request` returns false. It never returns by itself, so give it a thread.
    pub fn run(mut self, on_request: &mut dyn FnMut(Request) -> bool) {
        while self.connect() {
            let mut goes_on = true;
            if let Some(folder) = self.read() {
                let (answer, wait) = sync_channel(1);
                goes_on = on_request(Request { folder, answer });
                if wait.recv_timeout(ANSWER_LIMIT).is_ok() && self.pipe.write_all(&[1]).is_ok() {
                    // Waits until the answer was read. An error means the other copy is gone.
                    let _ = self.pipe.sync_all();
                }
            }
            // SAFETY: the pipe is open as long as `self`.
            if unsafe { DisconnectNamedPipe(handle(&self.pipe)) }.is_err() || !goes_on {
                return;
            }
        }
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
    fn read(&mut self) -> Option<Option<PathBuf>> {
        let mut message = vec![0; MAX_MESSAGE];
        // A message that is too long is an error here.
        let size = self.pipe.read(&mut message).ok()?;
        from_message(&message[..size])
    }
}

fn is_closing(error: &Error) -> bool {
    error.code() == windows::Win32::Foundation::ERROR_NO_DATA.to_hresult()
}

fn to_message(folder: Option<&Path>) -> Vec<u8> {
    let mut message = vec![u8::from(folder.is_some())];
    message.extend(folder.iter().flat_map(|folder| folder.as_os_str().encode_wide()).flat_map(u16::to_le_bytes));
    message
}

fn from_message(message: &[u8]) -> Option<Option<PathBuf>> {
    let (kind, path) = message.split_first()?;
    let (units, rest) = path.as_chunks::<2>();
    match kind {
        0 if path.is_empty() => Some(None),
        1 if rest.is_empty() && !units.is_empty() => {
            let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            Some(Some(OsString::from_wide(&units).into()))
        }
        _ => None,
    }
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
fn send(name: &str, user: &User, message: &[u8]) -> io::Result<()> {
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
    pipe.read_exact(&mut [0])
}

fn handle(pipe: &File) -> HANDLE {
    HANDLE(pipe.as_raw_handle())
}

/// The user this program runs as.
struct User {
    /// As 8-byte numbers, because Windows reads parts of it as larger numbers.
    sid: Vec<u64>,
    session: u32,
}

impl User {
    fn current() -> io::Result<Self> {
        let mut token = HANDLE::default();
        // SAFETY: the token is closed once, after its last use. The id inside `user` points into `user`, which
        // is alive while it is copied, and the copy has room for the whole id.
        unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let user = token_information(token, TokenUser);
            let session = token_information(token, TokenSessionId);
            CloseHandle(token)?;
            let user = user?;
            let id = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let bytes = GetLengthSid(id) as usize;
            let mut sid = vec![0_u64; bytes.div_ceil(8)];
            std::ptr::copy_nonoverlapping(id.0.cast::<u8>(), sid.as_mut_ptr().cast(), bytes);
            Ok(Self { sid, session: *session?.as_ptr().cast() })
        }
    }

    fn id(&self) -> PSID {
        PSID(self.sid.as_ptr().cast_mut().cast())
    }

    /// Different for each user and each time they are signed in, because each has a desktop of their own.
    fn pipe_name(&self, app: &str) -> String {
        let sid: String = self.sid.iter().map(|part| format!("{part:x}-")).collect();
        format!(r"\\.\pipe\{app}-{sid}{}", self.session)
    }

    fn owns(&self, pipe: &File) -> io::Result<bool> {
        // More than an owner's id can need.
        let mut buffer = [0_u64; 64];
        let descriptor = PSECURITY_DESCRIPTOR(buffer.as_mut_ptr().cast());
        let (mut owner, mut by_default, mut needed) = (PSID::default(), BOOL(0), 0);
        // SAFETY: Windows writes at most the given size, and the owner points into `buffer`, which is still alive.
        unsafe {
            let size = size_of_val(&buffer) as u32;
            GetKernelObjectSecurity(handle(pipe), OWNER_SECURITY_INFORMATION.0, Some(descriptor), size, &mut needed)?;
            GetSecurityDescriptorOwner(descriptor, &mut owner, &mut by_default)?;
            Ok(!owner.is_invalid() && EqualSid(owner, self.id()).is_ok())
        }
    }
}

/// # Safety
/// `token` must be open.
unsafe fn token_information(token: HANDLE, what: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
    // More than one user's id can need.
    let mut buffer = vec![0_u64; 32];
    let mut used = 0;
    // SAFETY: Windows writes at most the size we give, and the caller keeps the token open.
    unsafe { GetTokenInformation(token, what, Some(buffer.as_mut_ptr().cast()), 256, &mut used)? };
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn name(test: &str) -> String {
        format!("test-{test}-{}", std::process::id())
    }

    #[test]
    fn a_second_copy_hands_its_folder_over() {
        let app = name("hand-over");
        let Start::First(listener) = start_or_hand_over(&app, None) else { panic!("not the first") };
        let (sender, folders) = channel();
        let running = thread::spawn(move || {
            listener.run(&mut |request| {
                request.accept();
                sender.send(request.folder.clone()).unwrap();
                request.folder.is_some()
            });
        });
        // Not valid text, but a possible name in Windows.
        let folder = PathBuf::from(OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x31]));
        assert!(matches!(start_or_hand_over(&app, Some(&folder)), Start::HandedOver));
        assert!(matches!(start_or_hand_over(&app, None), Start::HandedOver));
        running.join().unwrap();
        assert_eq!(folders.iter().collect::<Vec<_>>(), [Some(folder), None]);
    }

    #[test]
    fn of_two_copies_started_together_only_one_stays() {
        for round in 0..20 {
            let app = name(&format!("together-{round}"));
            let start = |app: String| {
                thread::spawn(move || match start_or_hand_over(&app, Some(Path::new(r"C:\"))) {
                    Start::First(listener) => {
                        listener.run(&mut |request| {
                            request.accept();
                            false
                        });
                        "first"
                    }
                    Start::HandedOver => "handed over",
                    Start::NoAnswer => "no answer",
                })
            };
            let copies = [start(app.clone()), start(app)];
            let mut ended = copies.map(|copy| copy.join().unwrap());
            ended.sort_unstable();
            assert_eq!(ended, ["first", "handed over"]);
        }
    }

    #[test]
    fn a_copy_that_does_not_answer_is_given_up_after_a_second() {
        let app = name("silent");
        let Start::First(_listener) = start_or_hand_over(&app, None) else { panic!("not the first") };
        let started = Instant::now();
        assert!(matches!(start_or_hand_over(&app, None), Start::NoAnswer));
        assert!(started.elapsed() < ANSWER_LIMIT + Duration::from_millis(500));
    }

    #[test]
    fn only_this_user_owns_and_opens_the_pipe() {
        let user = User::current().unwrap();
        let name = user.pipe_name(&name("owner"));
        let _pipe = create_pipe(&name, &user).unwrap();
        let client = OpenOptions::new().read(true).write(true).open(&name).unwrap();
        assert!(user.owns(&client).unwrap());
        // S-1-1-0, everyone.
        let everyone = User { sid: vec![0x0100_0000_0000_0101, 0], session: 0 };
        assert!(!everyone.owns(&client).unwrap());
    }

    #[test]
    fn a_message_that_makes_no_sense_is_refused() {
        for message in [&[][..], &[0, 1], &[1], &[1, 65], &[1, 65, 0, 66], &[2, 65, 0]] {
            assert_eq!(from_message(message), None, "{message:?}");
        }
        let folder = Path::new(r"C:\a");
        assert_eq!(from_message(&to_message(Some(folder))), Some(Some(folder.to_owned())));
        assert_eq!(from_message(&to_message(None)), Some(None));
    }
}
