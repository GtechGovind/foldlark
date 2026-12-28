//! What the app asks Windows as it starts: is a copy running already, and can Windows draw Mica.
//!
//! The first copy owns a named pipe that only the same user can open. A later copy sends what it was
//! asked to do through it, waits for the answer and closes. A pipe ends with its process, also after a crash.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED},
        System::{
            Pipes::{ConnectNamedPipe, DisconnectNamedPipe},
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
    core::{BOOL, Error, w},
};

use super::{
    handover::{create_pipe, handle, send},
    message::{Answer, MAX_MESSAGE, from_message, to_message},
    user::User,
};

pub use super::message::{Ask, Where};

/// The variable with another data folder, for tests.
pub const DATA: &str = "FOLDLARK_DATA";
/// The name of the app's folder and of the pipe between its copies.
pub const NAME: &str = "Foldlark";

/// After this the new copy opens its own window.
const ANSWER_LIMIT: Duration = Duration::from_secs(1);
/// How long a new copy waits for an old one to save its data and end.
const LEAVE_LIMIT: Duration = Duration::from_secs(3);
/// A command waits longer than the running copy may take, so it never gives up on something that is still done.
const COMMAND_LIMIT: Duration = Duration::from_millis(2500);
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
    match ask_running(name.clone(), to_message(ask, date), ANSWER_LIMIT) {
        Ok(Answer::Leaving) => {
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

/// What became of something that a command asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandedOver {
    /// The running copy does it.
    Taken,
    /// It cannot do it now. A short fixed code says why, such as "nothing_selected".
    Refused(String),
    NotRunning,
    /// The running copy is older and does not know this question. Nothing was done.
    NotUnderstood,
    Silent,
}

/// Gives `ask` to the running copy of `app`, for a program that is not the app itself. Waits for the answer.
pub fn hand_over(app: &str, ask: &Ask) -> HandedOver {
    let Ok(user) = User::current() else { return HandedOver::Silent };
    let started = Instant::now();
    // Without a date, no copy ends to make room for this program.
    match ask_running(user.pipe_name(app), to_message(ask, 0), COMMAND_LIMIT) {
        Ok(Answer::Taken) => HandedOver::Taken,
        Ok(Answer::Refused(code)) => HandedOver::Refused(code),
        Ok(Answer::Leaving) => HandedOver::Silent,
        Err(error) => match error.kind() {
            io::ErrorKind::NotFound => HandedOver::NotRunning,
            // It hangs up at once then. One that is too busy to answer hangs up as well, but only after its limit.
            io::ErrorKind::TimedOut | io::ErrorKind::PermissionDenied => HandedOver::Silent,
            _ if started.elapsed() < ANSWER_LIMIT => HandedOver::NotUnderstood,
            _ => HandedOver::Silent,
        },
    }
}

/// On its own thread, because a copy that hangs would keep the pipe waiting for ever.
fn ask_running(pipe: String, message: Vec<u8>, limit: Duration) -> io::Result<Answer> {
    let (answered, wait) = sync_channel(1);
    thread::Builder::new().name("hand over".into()).spawn(move || {
        let answer = User::current().and_then(|user| send(&pipe, &user, &message));
        // Nobody listens any more after the limit.
        let _ = answered.send(answer);
    })?;
    match wait.recv_timeout(limit) {
        Ok(answer) => Answer::from_bytes(&answer?).ok_or_else(|| io::ErrorKind::InvalidData.into()),
        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => Err(io::ErrorKind::TimedOut.into()),
    }
}

/// Settings, database, logs and saved pictures live here. Also the name that all copies with this data share.
///
/// Speed tests give another folder, so that they touch neither the user's data nor their running copy.
pub fn data_folder() -> (PathBuf, String) {
    if let Some(folder) = std::env::var_os(DATA) {
        let name = folder.to_string_lossy().replace(['\\', '/', ':'], "-");
        return (folder.into(), name);
    }
    let local = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    (local.join(NAME), NAME.into())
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
    answer: SyncSender<Answer>,
}

impl Request {
    /// Tells the other copy that it can close. Without this it opens its own window.
    ///
    /// False when it stopped waiting. A command counts what it asked as not done then.
    pub fn accept(&self) -> bool {
        self.answer.try_send(Answer::Taken).is_ok()
    }

    /// Tells a command that this is not possible now. `code` is a short fixed reason.
    pub fn refuse(&self, code: &'static str) {
        // The other side may have stopped waiting.
        let _ = self.answer.try_send(Answer::Refused(code.into()));
    }

    /// Tells the other copy to wait until this one has ended, and then to start itself.
    pub fn leave(&self) {
        let _ = self.answer.try_send(Answer::Leaving);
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
                    && self.pipe.write_all(&answer.to_bytes()).is_ok()
                {
                    // Waits until the answer was read. An error means the other copy is gone.
                    let _ = self.pipe.sync_all();
                    if answer == Answer::Leaving {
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
    error.code() == ERROR_NO_DATA.to_hresult()
}

#[cfg(test)]
#[path = "../../tests/unit/shell/instance.rs"]
mod tests;
