//! A pipe between two of our programs when one of them has admin rights. Such a program cannot get our own input
//! and output, so both sides check who is at the other end before a word is said.

use std::{
    collections::hash_map::RandomState,
    fs::{File, OpenOptions},
    hash::{BuildHasher, Hasher},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, GENERIC_ALL, HANDLE, WAIT_OBJECT_0},
        Security::{
            ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, CreateWellKnownSid, GetLengthSid,
            InitializeAcl, InitializeSecurityDescriptor, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
            SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, WinBuiltinAdministratorsSid,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION},
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
                NAMED_PIPE_MODE, PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_WAIT, PeekNamedPipe,
                SetNamedPipeHandleState,
            },
            Threading::{
                GetExitCodeProcess, GetProcessId, INFINITE, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
    },
    core::{BOOL, HSTRING, PWSTR},
};

use super::user::{User, owner_of};

const PLACE: &str = r"\\.\pipe\";
const NAME: &str = "undofold-admin-";
/// How often a waiting side looks again.
const LOOK: Duration = Duration::from_millis(20);

/// Who may come in through a [`Door`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guest {
    /// Only programs with admin rights. Without them, other programs of this user cannot even open the pipe.
    Administrator,
    /// Programs of this user, for tests.
    SameUser,
}

/// A program that we started.
pub struct Started(OwnedHandle);

impl From<OwnedHandle> for Started {
    fn from(process: OwnedHandle) -> Self {
        Self(process)
    }
}

impl Started {
    fn id(&self) -> u32 {
        // SAFETY: the process is open as long as `self`.
        unsafe { GetProcessId(HANDLE(self.0.as_raw_handle())) }
    }

    pub fn has_ended(&self) -> bool {
        // SAFETY: as above.
        unsafe { WaitForSingleObject(HANDLE(self.0.as_raw_handle()), 0) == WAIT_OBJECT_0 }
    }

    /// Waits for its end and gives the number it ended with.
    pub fn ended_with(&self) -> io::Result<u32> {
        let (process, mut number) = (HANDLE(self.0.as_raw_handle()), 0);
        // SAFETY: as above, and the number outlives the call.
        unsafe {
            WaitForSingleObject(process, INFINITE);
            GetExitCodeProcess(process, &mut number)?;
        }
        Ok(number)
    }
}

/// The app's side, before the other program has come.
pub struct Door {
    pipe: File,
    name: String,
}

impl Door {
    /// Its name cannot be guessed, and it fails when somebody else has a pipe with this name.
    pub fn new(guest: Guest) -> io::Result<Self> {
        let name = format!("{NAME}{:016x}{:016x}", random(), random());
        let user = User::current()?;
        let guest = match guest {
            Guest::Administrator => administrators()?,
            Guest::SameUser => user.sid.clone(),
        };
        let mode = PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let pipe = create(&format!("{PLACE}{name}"), &user, &guest, mode, 64 * 1024)?;
        Ok(Self { pipe, name })
    }

    /// What the other program needs to know for [`enter`].
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Waits until `program` has come in. An error when it is somebody else, or it ended, or took too long.
    pub fn wait_for(self, program: &Started, limit: Duration) -> io::Result<File> {
        let pipe = HANDLE(self.pipe.as_raw_handle());
        let started = Instant::now();
        loop {
            // SAFETY: the pipe is open as long as `self`. It was made not to wait, so this returns at once.
            let Err(error) = (unsafe { ConnectNamedPipe(pipe, None) }) else { continue };
            if error.code() == ERROR_PIPE_CONNECTED.to_hresult() {
                break;
            }
            let listens = error.code() == ERROR_PIPE_LISTENING.to_hresult();
            if !listens && error.code() != ERROR_NO_DATA.to_hresult() {
                return Err(error.into());
            }
            if !listens || program.has_ended() {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if started.elapsed() > limit {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(LOOK);
        }
        let (mut guest, mode) = (0, PIPE_READMODE_BYTE | PIPE_WAIT);
        // SAFETY: the pipe is open, and the numbers outlive the calls.
        unsafe {
            GetNamedPipeClientProcessId(pipe, &mut guest)?;
            SetNamedPipeHandleState(pipe, Some(&mode), None, None)?;
        }
        // The process is still open here, so no other one can have its number.
        if guest != program.id() { Err(io::ErrorKind::PermissionDenied.into()) } else { Ok(self.pipe) }
    }
}

/// The other program's side: goes to the pipe that `app` made, and says as which user the app runs.
///
/// An error when the pipe belongs to any other program.
pub fn enter(name: &str, app: &Path) -> io::Result<(File, String)> {
    let is_ours = |rest: &str| rest.len() == 32 && rest.bytes().all(|letter| letter.is_ascii_hexdigit());
    if !name.strip_prefix(NAME).is_some_and(is_ours) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The app may learn who we are, but cannot act as us.
    let mut options = OpenOptions::new();
    let options = options.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0);
    let pipe = options.open(format!("{PLACE}{name}"))?;
    let mut server = 0;
    // SAFETY: the pipe is open, and `server` outlives the call.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut server)? };
    if std::fs::canonicalize(program_of(server)?)? != std::fs::canonicalize(app)? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let user = owner_of(&pipe)?;
    Ok((pipe, user))
}

/// Reads from a pipe, but gives up when nothing comes for a while.
pub struct Patient<'a> {
    pub pipe: &'a File,
    pub limit: Duration,
}

impl io::Read for Patient<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let started = Instant::now();
        loop {
            let mut there = 0;
            // SAFETY: the pipe is open, and `there` outlives the call. It fails when the other side is gone.
            unsafe { PeekNamedPipe(HANDLE(self.pipe.as_raw_handle()), None, 0, None, Some(&mut there), None)? };
            if there > 0 {
                return io::Read::read(&mut self.pipe, to);
            }
            if started.elapsed() > self.limit {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(LOOK.min(started.elapsed()).max(Duration::from_millis(1)));
        }
    }
}

/// The program file of a running process.
fn program_of(process: u32) -> io::Result<PathBuf> {
    let mut path = vec![0; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: the process is closed once by `OwnedHandle`, and Windows is given the real length of `path`.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process)?;
        let process = OwnedHandle::from_raw_handle(process.0);
        let process = HANDLE(process.as_raw_handle());
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)?;
    }
    Ok(PathBuf::from(String::from_utf16(&path[..length as usize]).map_err(io::Error::other)?))
}

/// The standard library takes these numbers from Windows' source of random numbers.
fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

fn administrators() -> io::Result<Vec<u64>> {
    // More than any id needs.
    let mut sid = vec![0_u64; 9];
    let mut size = size_of_val(sid.as_slice()) as u32;
    // SAFETY: Windows writes at most `size` bytes to `sid`, and both outlive the call.
    unsafe { CreateWellKnownSid(WinBuiltinAdministratorsSid, None, Some(PSID(sid.as_mut_ptr().cast())), &mut size)? };
    Ok(sid)
}

/// Makes a pipe that belongs to `owner` and that only `guest` may open. Both are ids as Windows keeps them.
///
/// Fails when a pipe with this name exists. Windows decides, so of two programs only one wins.
pub(super) fn create(name: &str, owner: &User, guest: &[u64], mode: NAMED_PIPE_MODE, size: u32) -> io::Result<File> {
    let guest = PSID(guest.as_ptr().cast_mut().cast());
    // SAFETY: the id is whole and outlives the call.
    let length = unsafe { GetLengthSid(guest) } as usize;
    let mut acl = vec![0_u64; (size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() + length).div_ceil(8)];
    let acl_size = u32::try_from(acl.len() * 8).map_err(io::Error::other)?;
    let acl: *mut ACL = acl.as_mut_ptr().cast();
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let access = PSECURITY_DESCRIPTOR((&raw mut descriptor).cast());
    // SAFETY: the list, the descriptor and both ids outlive every call here, the list has room for one
    // entry, and the handle is new and owned by nobody else.
    unsafe {
        InitializeAcl(acl, acl_size, ACL_REVISION)?;
        AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL.0, guest)?;
        // 1 is the only version of this structure.
        InitializeSecurityDescriptor(access, 1)?;
        SetSecurityDescriptorDacl(access, true, Some(acl), false)?;
        SetSecurityDescriptorOwner(access, Some(owner.id()), false)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: access.0,
            bInheritHandle: BOOL(0),
        };
        let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE;
        let pipe = CreateNamedPipeW(&HSTRING::from(name), open, mode, 1, size, size, 0, Some(&attributes));
        if pipe.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(pipe.0))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/pipe.rs"]
mod tests;
