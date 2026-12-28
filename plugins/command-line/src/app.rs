//! Talks to the running app, or starts it.

use std::{
    ffi::OsString,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use backend_core::actions::Action;
use backend_system::shell::{
    instance::{Ask, HandedOver, hand_over},
    program::installed_program,
};
use windows::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation},
    System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
};

use crate::texts::{reason, t, t_with};

const PROGRAM: &str = "foldlark.exe";
/// How long the app may take to start, and a folder to load, before an action runs in it.
const READY_LIMIT: Duration = Duration::from_secs(10);
/// How long something that was just made may take to appear in its folder.
const APPEAR_LIMIT: Duration = Duration::from_secs(2);
const TRY_AGAIN: Duration = Duration::from_millis(50);

/// Why something was not done.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    NotFound(PathBuf),
    /// The app is there but cannot do this now. The code comes from the app.
    NotNow(String),
    OtherVersion,
    /// It may still do it.
    NoAnswer,
    NotInstalled,
    NotStarted,
}

impl Trouble {
    /// A short fixed text for the log. What the app said is in its own log.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::NotNow(_) => "not_now",
            Self::OtherVersion => "other_version",
            Self::NoAnswer => "no_answer",
            Self::NotInstalled => "not_installed",
            Self::NotStarted => "not_started",
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::NotFound(path) => t_with("command.not_found", path.display()),
            Self::NotNow(code) => reason(code).into_owned(),
            Self::OtherVersion => t("command.other_version").into(),
            Self::NoAnswer => t("command.no_answer").into(),
            Self::NotInstalled => t("command.not_installed").into(),
            Self::NotStarted => t("command.not_started").into(),
        }
    }
}

pub struct App {
    /// The name of the pipe to the running copy.
    name: String,
    program: PathBuf,
}

impl App {
    /// The app beside this program, or the installed one.
    pub fn new(name: String) -> Result<Self, Trouble> {
        let beside = std::env::current_exe().ok().map(|program| program.with_file_name(PROGRAM));
        let program = beside.into_iter().chain(installed_program().ok()).find(|program| program.is_file());
        Ok(Self { name, program: program.ok_or(Trouble::NotInstalled)? })
    }

    /// Shows something in the running app, or starts the app with it.
    pub fn open(&self, ask: &Ask) -> Result<(), Trouble> {
        match hand_over(&self.name, ask) {
            HandedOver::Taken => Ok(()),
            HandedOver::Refused(code) => Err(Trouble::NotNow(code)),
            HandedOver::NotUnderstood => Err(Trouble::OtherVersion),
            // A copy that hangs must not keep people from their files. The new one opens its own window.
            HandedOver::NotRunning | HandedOver::Silent => self.start(ask),
        }
    }

    /// Runs `action` in the window used last. With `item`, only when exactly this one is selected.
    /// With `just_opened`, the app may still be starting.
    pub fn run(&self, action: &Action, item: Option<PathBuf>, just_opened: bool) -> Result<(), Trouble> {
        let started = Instant::now();
        let ask = Ask::Run { action: action.short_name().into(), on: item };
        let has_item = matches!(ask, Ask::Run { on: Some(_), .. });
        self.wait_until_ready(started, just_opened)?;
        loop {
            let code = match hand_over(&self.name, &ask) {
                HandedOver::Taken => return Ok(()),
                HandedOver::NotUnderstood => return Err(Trouble::OtherVersion),
                // Not asked again: it may still do it, and an action must never run twice.
                HandedOver::Silent => return Err(Trouble::NoAnswer),
                HandedOver::NotRunning => return Err(Trouble::NotNow("no_window".into())),
                HandedOver::Refused(code) => code,
            };
            let limit = match code.as_str() {
                "loading" => READY_LIMIT,
                "not_selected" if has_item => APPEAR_LIMIT,
                _ => Duration::ZERO,
            };
            if started.elapsed() >= limit {
                return Err(Trouble::NotNow(code));
            }
            thread::sleep(TRY_AGAIN);
        }
    }

    /// An app that was just started does not listen yet. This question changes nothing, so it can be asked often.
    fn wait_until_ready(&self, started: Instant, just_opened: bool) -> Result<(), Trouble> {
        loop {
            match hand_over(&self.name, &Ask::Ready) {
                HandedOver::Silent => {}
                HandedOver::NotRunning if just_opened => {}
                _ => return Ok(()),
            }
            if started.elapsed() >= READY_LIMIT {
                return Err(Trouble::NoAnswer);
            }
            thread::sleep(TRY_AGAIN);
        }
    }

    /// Starts the app. It has no other window then, so where to open makes no difference.
    fn start(&self, ask: &Ask) -> Result<(), Trouble> {
        keep_our_output();
        let mut app = Command::new(&self.program);
        app.args(arguments(ask)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Otherwise the folder of the terminal could not be deleted while the app runs.
        if let Some(folder) = self.program.parent() {
            app.current_dir(folder);
        }
        // Not waited for: the app belongs to the user from here on.
        app.spawn().map(drop).map_err(|_| Trouble::NotStarted)
    }
}

/// As explorer.exe would get it.
fn arguments(ask: &Ask) -> Option<OsString> {
    match ask {
        Ask::Select(path) | Ask::OpenIn { path, select: true, .. } if path.to_str().is_some() => {
            let mut argument = OsString::from("/select,");
            argument.push(path);
            Some(argument)
        }
        // The app shows a file selected in its folder too.
        Ask::Folder(path) | Ask::Select(path) | Ask::OpenIn { path, .. } => Some(path.into()),
        Ask::Window | Ask::Import | Ask::Ready | Ask::Run { .. } => None,
    }
}

/// The app must not get our output. A script that reads it would wait until the app ends.
fn keep_our_output() {
    for number in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: the handle is our own and stays open. Without one, the call only fails.
        let _ = unsafe {
            GetStdHandle(number).and_then(|handle| SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)))
        };
    }
}

#[cfg(test)]
#[path = "../tests/unit/app.rs"]
mod tests;
