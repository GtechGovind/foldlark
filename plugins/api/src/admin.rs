//! One job with admin rights. Unlike other plugins, `foldlark-admin-helper` cannot use our own input and output,
//! so it comes back through a pipe, where both sides check each other. See its README.

use std::{
    ffi::OsStr,
    fs::File,
    io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use backend_core::operations::admin::AdminWork;
use backend_system::shell::{
    ShellError,
    pipe::{Door, Guest, Patient, Started, enter},
    start_as_admin,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{PluginError, VERSION, Wish, read_message, write_message};

/// From the user's yes until the helper has come to the pipe.
const START_LIMIT: Duration = Duration::from_secs(30);
/// A slow drive may keep the helper busy this long before it says something again.
const SILENCE: Duration = Duration::from_secs(120);
/// How long the helper waits for the app. After that it stops, as if the user had stopped it.
const APP_SILENCE: Duration = Duration::from_secs(20);

/// How often a helper that stands still asks whether it may go on.
const LOOK: Duration = Duration::from_millis(200);

/// How far the job is. Both only grow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminProgress {
    pub items: u64,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize)]
enum FromHelper {
    /// Always the first message.
    Hello { version: u32 },
    /// The app answers each one with [`FromApp::GoOn`], [`FromApp::Rest`] or [`FromApp::Stop`].
    Progress(AdminProgress),
    /// For each item of the job `None`, or a short code of what went wrong.
    Done(Vec<Option<String>>),
    /// Nothing was changed at all.
    Refused(String),
}

#[derive(Serialize, Deserialize)]
enum FromApp {
    Work(AdminWork),
    GoOn,
    /// Ask again in a moment, and do nothing until then.
    Rest,
    Stop,
}

/// Starts the helper with the name of the pipe.
type Start = dyn Fn(&Path, &OsStr) -> Result<Started, ShellError> + Send + Sync;

/// The app's side.
pub struct AdminHelper {
    program: PathBuf,
    guest: Guest,
    start: Box<Start>,
}

impl AdminHelper {
    /// The helper beside our own program. Nothing starts yet.
    pub fn new() -> Self {
        let own = std::env::current_exe().unwrap_or_default();
        Self {
            program: own.with_file_name("foldlark-admin-helper.exe"),
            guest: Guest::Administrator,
            start: Box::new(start_as_admin),
        }
    }

    /// Any program that calls [`do_one_job`], started without admin rights. For tests.
    pub fn without_rights(
        program: PathBuf,
        start: impl Fn(&Path, &OsStr) -> Result<Started, ShellError> + Send + Sync + 'static,
    ) -> Self {
        Self { program, guest: Guest::SameUser, start: Box::new(start) }
    }

    /// Whether the program is there at all.
    pub fn is_there(&self) -> bool {
        self.program.is_file()
    }

    /// Lets Windows ask the user and then waits until the job is done. [`PluginError::Stopped`] when the user said no.
    ///
    /// `on_progress` says what the job should do next. The answer has one entry for each item of the job.
    /// Never call it from the window's thread.
    pub fn run(
        &self,
        work: AdminWork,
        on_progress: &mut dyn FnMut(AdminProgress) -> Wish,
    ) -> Result<Vec<Option<String>>, PluginError> {
        if !self.is_there() {
            return Err(PluginError::Missing);
        }
        let door = Door::new(self.guest).map_err(|_| PluginError::Broken)?;
        let name = OsStr::new(door.name()).to_owned();
        let helper = (self.start)(&self.program, &name).map_err(|error| match error {
            ShellError::Cancelled => PluginError::Stopped,
            _ => PluginError::Missing,
        })?;
        let pipe = door.wait_for(&helper, START_LIMIT).map_err(not_understood)?;
        match hear(&pipe, SILENCE).map_err(not_understood)? {
            FromHelper::Hello { version: VERSION } => {}
            FromHelper::Hello { .. } => return Err(PluginError::OtherVersion),
            _ => return Err(PluginError::Broken),
        }
        say(&pipe, &FromApp::Work(work)).map_err(|error| match error.kind() {
            io::ErrorKind::FileTooLarge => PluginError::Failed("too_many".into()),
            _ => PluginError::Broken,
        })?;
        loop {
            match hear(&pipe, SILENCE).map_err(not_understood)? {
                FromHelper::Progress(progress) => {
                    let next = match on_progress(progress) {
                        Wish::GoOn => FromApp::GoOn,
                        Wish::Rest => FromApp::Rest,
                        Wish::Stop => FromApp::Stop,
                    };
                    say(&pipe, &next).map_err(not_understood)?;
                }
                FromHelper::Done(codes) => return Ok(codes),
                FromHelper::Refused(code) => return Err(PluginError::Failed(code)),
                FromHelper::Hello { .. } => return Err(PluginError::Broken),
            }
        }
    }
}

impl Default for AdminHelper {
    fn default() -> Self {
        Self::new()
    }
}

/// The app's side of the pipe, as the helper sees it.
pub struct App {
    pipe: File,
    /// The user the app runs as, as Windows writes an id. Not always the one who gave the admin rights.
    pub user: String,
    stopped: bool,
}

impl App {
    /// Says how far the job is, and waits while the user wants it to stand still. False when it should stop, also
    /// when the app is gone.
    pub fn progress(&mut self, progress: AdminProgress) -> bool {
        while !self.stopped {
            let answer = say(&self.pipe, &FromHelper::Progress(progress)).and_then(|()| hear(&self.pipe, APP_SILENCE));
            match answer {
                Ok(FromApp::GoOn) => return true,
                Ok(FromApp::Rest) => thread::sleep(LOOK),
                _ => self.stopped = true,
            }
        }
        false
    }
}

/// The helper's side: gets one job from `app`, does it and says how it went. This is all its `main` calls.
///
/// `pipe` is the only argument the helper was started with. An error, and nothing done, when the pipe does not belong
/// to `app`. `work` gives one entry for each item, or a code when it refused the job and changed nothing.
pub fn do_one_job(
    pipe: &str,
    app: &Path,
    work: impl FnOnce(AdminWork, &mut App) -> Result<Vec<Option<&'static str>>, &'static str>,
) -> io::Result<()> {
    let (pipe, user) = enter(pipe, app)?;
    say(&pipe, &FromHelper::Hello { version: VERSION })?;
    let FromApp::Work(job) = hear(&pipe, APP_SILENCE)? else { return Err(io::ErrorKind::InvalidData.into()) };
    let mut app = App { pipe, user, stopped: false };
    let last = match work(job, &mut app) {
        Ok(codes) => FromHelper::Done(codes.into_iter().map(|code| code.map(Into::into)).collect()),
        Err(code) => FromHelper::Refused(code.into()),
    };
    say(&app.pipe, &last)
}

fn say(mut pipe: &File, message: &impl Serialize) -> io::Result<()> {
    write_message(&mut pipe, message)
}

fn hear<T: DeserializeOwned>(pipe: &File, limit: Duration) -> io::Result<T> {
    read_message(&mut Patient { pipe, limit })
}

fn not_understood(error: io::Error) -> PluginError {
    if error.kind() == io::ErrorKind::TimedOut { PluginError::TooSlow } else { PluginError::Broken }
}
