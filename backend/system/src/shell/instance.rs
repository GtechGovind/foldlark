//! What the app asks Windows as it starts: is a copy running already, and can Windows draw Mica.
//!
//! The first copy owns a named pipe that only the same user can open. A later copy sends what it was
//! asked to do through it, waits for the answer and closes. A pipe ends with its process, also after a crash.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED},
        System::{
            Pipes::{ConnectNamedPipe, DisconnectNamedPipe, PeekNamedPipe},
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::WindowsAndMessaging::{
            MB_ICONWARNING, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            SystemParametersInfoW,
        },
    },
    core::{BOOL, Error, HSTRING, w},
};

use super::{
    handover::{create_pipe, handle, send},
    message::{Answer, MAX_MESSAGE, from_message, to_message},
    user::User,
};

pub use super::{
    data_folder::{DataFolder, data_folder},
    message::{Ask, Where},
};

/// The variable with another data folder, for tests.
pub const DATA: &str = "FOLDLARK_DATA";
/// The name of the app's folder and of the pipe between its copies.
pub const NAME: &str = "Foldlark";

/// How long a new copy tries to reach the running one, or waits for it to save its data and end.
const START_LIMIT: Duration = Duration::from_secs(5);
/// How long the other side may take to write its message, or the window of this one to answer it.
const ANSWER_LIMIT: Duration = Duration::from_secs(1);
/// Between two looks at a pipe.
const LOOK_AGAIN: Duration = Duration::from_millis(5);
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
    /// Another copy runs, but it is stuck. Say so and close: two would write to the same files.
    NoAnswer,
    /// Something else has the pipe, or none can be made. Later starts cannot reach this copy.
    NoPipe,
}

/// Looks for a running copy of `app` and gives it `ask`. Takes a few seconds only when that one ends first or is stuck.
pub fn start_or_hand_over(app: &str, ask: &Ask) -> Start {
    start_as(app, ask, program_date())
}

fn start_as(app: &str, ask: &Ask, date: u64) -> Start {
    let Ok(user) = User::current() else { return Start::NoPipe };
    let (name, started) = (user.pipe_name(app), Instant::now());
    loop {
        if let Ok(pipe) = create_pipe(&name, &user) {
            return Start::First(Listener { pipe, date, is_ending: Arc::default() });
        }
        let left = START_LIMIT.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Start::NoAnswer;
        }
        match ask_running(name.clone(), to_message(ask, date), left) {
            Ok(Answer::Leaving) => {}
            Ok(_) => return Start::HandedOver,
            // Another user of this PC made it.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return Start::NoPipe,
            // It may have ended just now, or its window is busy.
            Err(_) => {}
        }
        thread::sleep(LOOK_AGAIN);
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
        let answer = User::current().and_then(|user| send(&pipe, &user, &message, limit));
        // Nobody listens any more after the limit.
        let _ = answered.send(answer);
    })?;
    match wait.recv_timeout(limit) {
        Ok(answer) => Answer::from_bytes(&answer?).ok_or_else(|| io::ErrorKind::InvalidData.into()),
        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => Err(io::ErrorKind::TimedOut.into()),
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

/// Shows a message before there is any window, and waits until the user has closed it.
pub fn show_message(title: &str, text: &str) {
    // SAFETY: both texts live until the call returns.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | MB_ICONWARNING) };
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
    is_ending: Arc<AtomicBool>,
}

/// Another copy was started, or a command asks something.
pub struct Request {
    pub ask: Ask,
    /// The other copy is a newer program than this one.
    pub newer: bool,
    /// `None` when the other side has its answer already.
    answer: Option<SyncSender<Answer>>,
}

impl Request {
    /// Tells the other side that it is done. False when that one stopped waiting: a command counts what it asked as
    /// not done then, and a newer copy asks again.
    pub fn accept(&self) -> bool {
        self.answer.is_none() || self.tell(Answer::Taken)
    }

    /// Tells a command that this is not possible now. `code` is a short fixed reason.
    pub fn refuse(&self, code: &'static str) {
        // The other side may have stopped waiting.
        self.tell(Answer::Refused(code.into()));
    }

    /// Tells the other copy to wait until this one has ended, and then to start itself. False when it stopped waiting.
    pub fn leave(&self) -> bool {
        self.tell(Answer::Leaving)
    }

    fn tell(&self, answer: Answer) -> bool {
        self.answer.as_ref().is_some_and(|other| other.try_send(answer).is_ok())
    }
}

impl Listener {
    /// Set this when the program ends. Later copies then wait for that and start themselves.
    pub fn ending(&self) -> Arc<AtomicBool> {
        self.is_ending.clone()
    }

    /// Waits for other copies until `on_request` returns false. It never returns by itself, so give it a thread, and
    /// at once: other copies do not wait long.
    ///
    /// A start of the same program is told right here that it can close, however busy the window is. When it was gone
    /// already, `on_request` never hears of it.
    ///
    /// After [`Request::leave`] it returns itself. The other copy starts when it is dropped or the program
    /// ends, so keep it until all data is saved.
    pub fn run(mut self, on_request: &mut dyn FnMut(Request) -> bool) -> Option<Self> {
        while self.connect() {
            let mut goes_on = true;
            if let Some((ask, date)) = self.read() {
                // Only commands come without a date.
                let (newer, is_start) = (date > self.date, date > 0);
                if is_start && self.is_ending.load(Ordering::Relaxed) {
                    if self.tell(&Answer::Leaving) {
                        return Some(self);
                    }
                } else if is_start && !newer {
                    if self.tell(&Answer::Taken) {
                        goes_on = on_request(Request { ask, newer, answer: None });
                    }
                } else {
                    let (answer, wait) = sync_channel(1);
                    goes_on = on_request(Request { ask, newer, answer: Some(answer) });
                    if let Ok(answer) = wait.recv_timeout(ANSWER_LIMIT)
                        && self.tell(&answer)
                        && answer == Answer::Leaving
                    {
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

    /// False when the other side is gone.
    fn tell(&mut self, answer: &Answer) -> bool {
        let is_told = self.pipe.write_all(&answer.to_bytes()).is_ok();
        if is_told {
            // It hangs up once it has read the answer. Hanging up here would take that away.
            self.wait_for_message();
        }
        is_told
    }

    /// Whether the other side has written something. False when it hung up, or takes too long.
    fn wait_for_message(&self) -> bool {
        let started = Instant::now();
        while started.elapsed() < ANSWER_LIMIT {
            let mut size = 0;
            // SAFETY: the pipe is open as long as `self`, and `size` outlives the call.
            match unsafe { PeekNamedPipe(handle(&self.pipe), None, 0, None, Some(&mut size), None) } {
                Ok(()) if size > 0 => return true,
                Ok(()) => thread::sleep(LOOK_AGAIN),
                Err(_) => return false,
            }
        }
        false
    }

    fn connect(&self) -> bool {
        // SAFETY: the pipe is open as long as `self`, and it was made for calls that wait.
        match unsafe { ConnectNamedPipe(handle(&self.pipe), None) } {
            Ok(()) => true,
            // The other copy was faster. One that is already gone again fails at reading.
            Err(error) => error.code() == ERROR_PIPE_CONNECTED.to_hresult() || is_closing(&error),
        }
    }

    /// `None` when the message makes no sense, or none comes.
    fn read(&mut self) -> Option<(Ask, u64)> {
        if !self.wait_for_message() {
            return None;
        }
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
