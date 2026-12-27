//! The pipe between the running copy and later ones. Only the same user can open it.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_PIPE_BUSY, GENERIC_ALL, HANDLE},
        Security::{
            ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, InitializeAcl, InitializeSecurityDescriptor,
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl,
            SetSecurityDescriptorOwner,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION},
        System::Pipes::{
            CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_TYPE_MESSAGE,
        },
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
    core::{BOOL, HSTRING},
};

use super::{
    message::{MAX_ANSWER, MAX_MESSAGE},
    user::User,
};

/// How long a pipe may be busy with somebody else.
const BUSY_LIMIT: Duration = Duration::from_secs(1);

/// Fails when a pipe with this name exists. Windows decides, so of two copies started together only one wins.
pub(super) fn create_pipe(name: &str, user: &User) -> io::Result<File> {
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
            MAX_ANSWER as u32,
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
pub(super) fn send(name: &str, user: &User, message: &[u8]) -> io::Result<Vec<u8>> {
    let started = Instant::now();
    let mut pipe = loop {
        // The other side may learn who we are, but cannot act as us.
        let options =
            OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name);
        match options {
            Err(error)
                if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed()) && started.elapsed() < BUSY_LIMIT =>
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
    // The answer was written in one piece, so it also arrives in one.
    let mut answer = vec![0; MAX_ANSWER];
    let size = pipe.read(&mut answer)?;
    answer.truncate(size);
    Ok(answer)
}

pub(super) fn handle(pipe: &File) -> HANDLE {
    HANDLE(pipe.as_raw_handle())
}
