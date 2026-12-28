//! The app's side: starts a plugin when it is first needed, asks it, and ends it when it misbehaves.

use std::{
    collections::HashMap,
    ffi::OsString,
    fmt, io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::logs::{Job, events};
use serde::{Serialize, de::DeserializeOwned};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            Threading::CREATE_NO_WINDOW,
        },
    },
    core::PCWSTR,
};

use crate::{FromPlugin, ToPlugin, VERSION, read_message, write_message};

/// New starts after a failure, until one question was answered again.
const MAX_RESTARTS: u32 = 3;
const START_LIMIT: Duration = Duration::from_secs(5);
/// How long a stopped question may still take to end by itself.
const CANCEL_LIMIT: Duration = Duration::from_secs(2);
/// How often a waiting question looks whether it was stopped.
const LOOK: Duration = Duration::from_millis(50);

/// Why there is no answer. The app works on without the plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginError {
    /// The program is not there, or Windows did not start it.
    Missing,
    /// It belongs to another version of the app.
    OtherVersion,
    /// It was silent for too long.
    TooSlow,
    /// It crashed or sent something that makes no sense.
    Broken,
    /// It failed again after every new start. It stays off until the app starts again.
    GaveUp,
    /// The caller stopped the question.
    Stopped,
    /// The plugin works, but could not do this. The code comes from the plugin.
    Failed(String),
}

impl PluginError {
    /// A short fixed text for the log.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing => "plugin_missing",
            Self::OtherVersion => "plugin_other_version",
            Self::TooSlow => "plugin_too_slow",
            Self::Broken => "plugin_broken",
            Self::GaveUp => "plugin_gave_up",
            Self::Stopped => "stopped",
            Self::Failed(_) => "plugin_failed",
        }
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str(self.code())
    }
}

impl std::error::Error for PluginError {}

/// One extra service in a program of its own.
pub struct Plugin {
    program: PathBuf,
    arguments: Vec<OsString>,
    frees_programs: bool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    running: Option<Arc<Connection>>,
    failures: u32,
}

impl Plugin {
    /// The plugin `foldlark-<name>.exe` beside our own program. It writes its logs below `data`.
    /// Nothing starts yet.
    pub fn new(name: &str, data: &Path) -> Self {
        let own = std::env::current_exe().unwrap_or_default();
        Self::at(own.with_file_name(format!("foldlark-{name}.exe")), vec![data.into()])
    }

    /// Any program that calls [`crate::serve`].
    pub fn at(program: PathBuf, arguments: Vec<OsString>) -> Self {
        Self { program, arguments, frees_programs: false, state: Mutex::default() }
    }

    /// For a plugin that starts programs for the user. They stay open when the plugin or the app ends.
    pub fn frees_programs(self) -> Self {
        Self { frees_programs: true, ..self }
    }

    /// Asks one question and waits for the whole answer. `on_part` gets what arrives before the end.
    ///
    /// Fails when nothing arrives for `silence`, or soon after `is_stopped` says so. Many threads may ask at
    /// the same time, but never the window's.
    pub fn call<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        question: &impl Serialize,
        silence: Duration,
        is_stopped: &dyn Fn() -> bool,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, PluginError> {
        let job = Job::start(events::PLUGIN_CALL);
        let mut closed_before = false;
        let result = loop {
            let connection = match self.connection() {
                Ok(connection) => connection,
                Err(error) => break Err(error),
            };
            match connection.ask(question, silence, is_stopped, on_part) {
                // It closed because it had nothing to do, just as we asked. A good one does not do that twice.
                Err(Broken::Closed) if !closed_before => closed_before = true,
                Err(Broken::Closed) => {
                    self.give_up(&connection);
                    break Err(PluginError::Broken);
                }
                Err(Broken::Error(error)) => {
                    if matches!(error, PluginError::TooSlow | PluginError::Broken) {
                        self.give_up(&connection);
                    }
                    break Err(error);
                }
                Ok(answer) => {
                    self.state().failures = 0;
                    break Ok(answer);
                }
            }
        };
        match &result {
            Ok(_) => job.done(None),
            // The log then says "cancelled".
            Err(PluginError::Stopped) => drop(job),
            Err(error) => job.failed(error.code()),
        }
        result
    }

    /// The running program, or a new one.
    fn connection(&self) -> Result<Arc<Connection>, PluginError> {
        let mut state = self.state();
        if let Some(running) = state.running.as_ref().filter(|running| running.is_open()) {
            return Ok(running.clone());
        }
        if state.failures > MAX_RESTARTS {
            return Err(PluginError::GaveUp);
        }
        let started = Connection::start(&self.program, &self.arguments, self.frees_programs);
        if matches!(started, Err(PluginError::TooSlow | PluginError::Broken)) {
            state.failures += 1;
        }
        let running = Arc::new(started?);
        state.running = Some(running.clone());
        Ok(running)
    }

    /// Ends a program that misbehaved. Other questions to it fail too, and count as one failure together.
    fn give_up(&self, broken: &Arc<Connection>) {
        let mut state = self.state();
        if state.running.take_if(|running| Arc::ptr_eq(running, broken)).is_some() {
            state.failures += 1;
        }
        broken.kill();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Who waits for which answer. `None` when the program is gone.
type Waiting = Arc<Mutex<Option<HashMap<u64, Sender<FromPlugin>>>>>;

/// One running program.
struct Connection {
    child: Mutex<Child>,
    /// What to ask next. A thread writes it, because a program that does not read would make us wait.
    questions: Sender<ToPlugin>,
    waiting: Waiting,
    next: AtomicU64,
    /// Windows ends the program when this is closed, also when the app crashes.
    _ends_with_us: OwnedHandle,
}

enum Broken {
    /// The program ended before it began.
    Closed,
    Error(PluginError),
}

impl Connection {
    fn start(program: &Path, arguments: &[OsString], frees_programs: bool) -> Result<Self, PluginError> {
        let spawned = Command::new(program)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
        let mut child = spawned.map_err(|_| PluginError::Missing)?;
        let (Some(mut input), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(PluginError::Missing);
        };
        let ends_with_us = match end_with_us(&child, frees_programs) {
            Ok(ends_with_us) => ends_with_us,
            Err(_) => {
                let _ = child.kill();
                return Err(PluginError::Missing);
            }
        };

        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let (questions, to_write) = channel();
        let (greet, greeting) = channel();
        let read_waiting = waiting.clone();
        let threads = thread::Builder::new()
            .name("plugin answers".into())
            .spawn(move || {
                let _ = greet.send(read_message(&mut output));
                read_answers(&mut output, &read_waiting);
            })
            .and_then(|_| {
                thread::Builder::new().name("plugin questions".into()).spawn(move || {
                    // Ends when the connection is dropped, which closes the program's input.
                    while let Ok(question) = to_write.recv() {
                        if write_message(&mut input, &question).is_err() {
                            return;
                        }
                    }
                })
            });
        let connection =
            Self { child: Mutex::new(child), questions, waiting, next: AtomicU64::new(0), _ends_with_us: ends_with_us };
        threads.map_err(|_| PluginError::Missing)?;
        match greeting.recv_timeout(START_LIMIT) {
            Ok(Ok(FromPlugin::Hello { version: VERSION })) => Ok(connection),
            Ok(Ok(FromPlugin::Hello { .. })) => Err(PluginError::OtherVersion),
            Err(RecvTimeoutError::Timeout) => Err(PluginError::TooSlow),
            _ => Err(PluginError::Broken),
        }
    }

    fn ask<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        question: &impl Serialize,
        silence: Duration,
        is_stopped: &dyn Fn() -> bool,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, Broken> {
        let failed = |code: &str| Broken::Error(PluginError::Failed(code.into()));
        let body = serde_json::to_value(question).map_err(|_| failed("bad_question"))?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, answers) = channel();
        match &mut *self.waiting() {
            Some(waiting) => _ = waiting.insert(id, sender),
            None => return Err(Broken::Closed),
        }
        let result = if self.questions.send(ToPlugin::Ask { id, body }).is_ok() {
            self.wait(id, &answers, silence, is_stopped, on_part)
        } else {
            Err(Broken::Error(PluginError::Broken))
        };
        if let Some(waiting) = &mut *self.waiting() {
            waiting.remove(&id);
        }
        result
    }

    fn wait<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        id: u64,
        answers: &Receiver<FromPlugin>,
        silence: Duration,
        is_stopped: &dyn Fn() -> bool,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, Broken> {
        let broken = |_| Broken::Error(PluginError::Broken);
        let mut heard = Instant::now();
        let mut stopped: Option<Instant> = None;
        loop {
            if stopped.is_none() && is_stopped() {
                stopped = Some(Instant::now());
                // An error means the program is gone, which the next step sees.
                let _ = self.questions.send(ToPlugin::Cancel { id });
            }
            let (since, limit) = stopped.map_or((heard, silence), |at| (at, CANCEL_LIMIT));
            let left = limit.saturating_sub(since.elapsed());
            match answers.recv_timeout(left.min(LOOK)) {
                Ok(FromPlugin::Done { .. } | FromPlugin::Failed { .. }) if stopped.is_some() => {
                    return Err(Broken::Error(PluginError::Stopped));
                }
                Ok(FromPlugin::Part { .. }) if stopped.is_some() => {}
                Ok(FromPlugin::Part { body, .. }) => {
                    heard = Instant::now();
                    on_part(serde_json::from_value(body).map_err(broken)?);
                }
                Ok(FromPlugin::Done { body, .. }) => return serde_json::from_value(body).map_err(broken),
                Ok(FromPlugin::Failed { code, .. }) => return Err(Broken::Error(PluginError::Failed(code))),
                Ok(FromPlugin::Bye) => return Err(Broken::Closed),
                Ok(FromPlugin::Hello { .. }) | Err(RecvTimeoutError::Disconnected) => {
                    return Err(Broken::Error(PluginError::Broken));
                }
                Err(RecvTimeoutError::Timeout) if left.is_zero() => {
                    return Err(Broken::Error(PluginError::TooSlow));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn is_open(&self) -> bool {
        self.waiting().is_some()
    }

    fn kill(&self) {
        // An error means it has ended already.
        let _ = self.child.lock().unwrap_or_else(PoisonError::into_inner).kill();
    }

    fn waiting(&self) -> MutexGuard<'_, Option<HashMap<u64, Sender<FromPlugin>>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Hands each answer to the one who asked, until the program ends or sends rubbish.
fn read_answers(output: &mut ChildStdout, waiting: &Waiting) {
    let lock = || waiting.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        let message = read_message(output);
        let id = match &message {
            Ok(FromPlugin::Part { id, .. } | FromPlugin::Done { id, .. } | FromPlugin::Failed { id, .. }) => *id,
            other => {
                let said_bye = matches!(other, Ok(FromPlugin::Bye));
                for (_, sender) in lock().take().into_iter().flatten().filter(|_| said_bye) {
                    let _ = sender.send(FromPlugin::Bye);
                }
                return;
            }
        };
        if let (Ok(message), Some(open)) = (message, &*lock())
            && let Some(sender) = open.get(&id)
        {
            // Nobody waits any more after a limit.
            let _ = sender.send(message);
        }
    }
}

/// Makes Windows end `child` when the returned handle is closed, and the programs it started unless they are free.
fn end_with_us(child: &Child, frees_programs: bool) -> io::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if frees_programs {
        limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
    }
    // SAFETY: the new handle has no other owner, `limits` outlives the call and has the size we say, and the
    // child's handle is open as long as `child`.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
        let handle = HANDLE(job.as_raw_handle());
        let size = size_of_val(&limits) as u32;
        SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size)?;
        AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle()))?;
        Ok(job)
    }
}
