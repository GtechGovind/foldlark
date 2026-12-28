//! The pipe between the running copy and later ones. Only the same user can open it.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{ERROR_PIPE_BUSY, HANDLE},
    Storage::FileSystem::SECURITY_IDENTIFICATION,
    System::Pipes::{
        GetNamedPipeServerProcessId, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE,
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

use super::{
    message::{MAX_ANSWER, MAX_MESSAGE},
    pipe,
    user::User,
};

/// How long a pipe may be busy with somebody else.
const BUSY_LIMIT: Duration = Duration::from_secs(1);

/// Fails when a pipe with this name exists. Windows decides, so of two copies started together only one wins.
pub(super) fn create_pipe(name: &str, user: &User) -> io::Result<File> {
    let mode = PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS;
    pipe::create(name, user, &user.sid, mode, MAX_MESSAGE.max(MAX_ANSWER) as u32)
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
