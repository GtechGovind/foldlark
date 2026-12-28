//! The app's side: starts a plugin when it is first needed, asks it, and ends it when it misbehaves.

use std::{
    collections::HashMap,
    ffi::OsString,
    fmt,
    io::{self, Read, Write},
    os::windows::{
        io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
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
        Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            Threading::{CREATE_NO_WINDOW, GetCurrentProcess, TerminateProcess},
        },
    },
    core::PCWSTR,
};

use crate::{
    FromPlugin, ToPlugin, VERSION, Wish,
    locked::{self, Job as LockedJob, Lock},
    read_message, write_message,
};

/// New starts after a failure, until one question was answered again.
const MAX_RESTARTS: u32 = 3;
const START_LIMIT: Duration = Duration::from_secs(5);
/// How long a stopped question may still take to end by itself.
const CANCEL_LIMIT: Duration = Duration::from_secs(2);
/// A shut in program without a question ends after this time. A good one says goodbye by itself a little earlier.
const IDLE_LIMIT: Duration = Duration::from_secs(65);
/// Answers in a row that nobody waits for, such as those that come after a limit. More is an attack.
const MOST_STRAY: u32 = 10_000;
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
    /// How a risky program is shut in. Others have no limit and the user's rights.
    locked: Option<Lock>,
    /// What it says when it starts.
    version: u32,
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
        Self { program, arguments, frees_programs: false, locked: None, version: VERSION, state: Mutex::default() }
    }

    /// For a plugin that starts programs for the user. They stay open when the plugin or the app ends.
    pub fn frees_programs(self) -> Self {
        Self { frees_programs: true, ..self }
    }

    /// For a plugin that opens risky files, or that somebody else wrote. It reaches no network, no other
    /// program and no file but the ones that [`Self::call_with`] hands over. So it writes no logs either, and
    /// questions to it are not logged: that is up to the caller.
    ///
    /// A bad file can end it, which says nothing about the next one. So it starts again as often as it is needed.
    /// It ends a minute after its last answer, whether it wants to or not.
    pub fn locked(self, lock: Lock) -> Self {
        Self { locked: Some(lock), ..self }
    }

    /// For programs that are not built with the app and so keep a version of their own.
    pub fn speaks(self, version: u32) -> Self {
        Self { version, ..self }
    }

    /// Asks one question and waits for the whole answer. `on_part` gets what arrives before the end,
    /// also after a stop, because what was done by then is done.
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
        self.call_with(&[], &|_| question, silence, is_stopped, on_part)
    }

    /// Like [`Self::call`], for long work that can also stand still for a while.
    pub fn call_resting<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        question: &impl Serialize,
        silence: Duration,
        wish: &dyn Fn() -> Wish,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, PluginError> {
        self.call_wishing(&[], &|_| question, silence, wish, on_part)
    }

    /// Like [`Self::call`], and hands over open files. `question` gets their numbers in the plugin, which must
    /// take and close each of them.
    pub fn call_with<Q: Serialize, P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        handles: &[BorrowedHandle],
        question: &dyn Fn(&[u64]) -> Q,
        silence: Duration,
        is_stopped: &dyn Fn() -> bool,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, PluginError> {
        let wish = || Wish::stop_if(is_stopped());
        self.call_wishing(handles, question, silence, &wish, on_part)
    }

    fn call_wishing<Q: Serialize, P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        handles: &[BorrowedHandle],
        question: &dyn Fn(&[u64]) -> Q,
        silence: Duration,
        wish: &dyn Fn() -> Wish,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, PluginError> {
        // A video asks for each of its pictures. Its caller logs what matters.
        let job = self.locked.is_none().then(|| Job::start(events::PLUGIN_CALL));
        let mut closed_before = false;
        let result = loop {
            let connection = match self.connection() {
                Ok(connection) => connection,
                Err(error) => break Err(error),
            };
            // An error means that it has just ended.
            let given = connection.give(handles).map_err(|_| Broken::Closed);
            let answer = given.and_then(|given| connection.ask(&question(&given), silence, wish, on_part));
            match answer {
                // It closed because it had nothing to do, just as we asked. A good one does not do that twice.
                Err(Broken::Closed) if !closed_before => {
                    closed_before = true;
                    self.state().running.take_if(|running| Arc::ptr_eq(running, &connection));
                }
                Err(Broken::Closed) => {
                    self.give_up(&connection);
                    break Err(PluginError::Broken);
                }
                Err(Broken::Error(error)) => {
                    if matches!(error, PluginError::TooSlow | PluginError::Broken) {
                        self.give_up(&connection);
                    }
                    if error == PluginError::Broken && connection.wanted_too_much() {
                        break Err(PluginError::Failed("too_much_memory".into()));
                    }
                    break Err(error);
                }
                Ok(answer) => {
                    self.state().failures = 0;
                    break Ok(answer);
                }
            }
        };
        match (&result, job) {
            (Ok(_), Some(job)) => job.done(None),
            // The log then says "cancelled".
            (Err(PluginError::Stopped), job) => drop(job),
            (Err(error), Some(job)) => job.failed(error.code()),
            (_, None) => {}
        }
        result
    }

    /// Whether the program runs now. For questions that are not worth a start.
    pub fn is_running(&self) -> bool {
        self.state().running.as_ref().is_some_and(|running| running.is_open())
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
        let started = Connection::start(self);
        if matches!(started, Err(PluginError::TooSlow | PluginError::Broken)) {
            state.failures += 1;
        }
        let running = Arc::new(started?);
        if self.locked.is_some() {
            // Without a thread it ends with the app at the latest.
            end_when_idle(&running);
        }
        state.running = Some(running.clone());
        Ok(running)
    }

    /// Ends a program that misbehaved. Other questions to it fail too, and count as one failure together.
    fn give_up(&self, broken: &Arc<Connection>) {
        let mut state = self.state();
        if state.running.take_if(|running| Arc::ptr_eq(running, broken)).is_some() {
            state.failures += u32::from(self.locked.is_none());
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
    process: OwnedHandle,
    /// What to ask next. A thread writes it, because a program that does not read would make us wait.
    questions: Sender<ToPlugin>,
    waiting: Waiting,
    next: AtomicU64,
    answered: Mutex<Instant>,
    /// Windows ends the program when this is closed, also when the app crashes.
    ends_with_us: EndsWithUs,
}

enum EndsWithUs {
    Free { _job: OwnedHandle },
    Locked(LockedJob),
}

/// A new program and the ways to it.
struct Started {
    process: OwnedHandle,
    ends_with_us: EndsWithUs,
    input: Box<dyn Write + Send>,
    output: Box<dyn Read + Send>,
}

enum Broken {
    /// The program ended before it began.
    Closed,
    Error(PluginError),
}

impl Connection {
    fn start(plugin: &Plugin) -> Result<Self, PluginError> {
        let started = match &plugin.locked {
            Some(lock) => start_locked(&plugin.program, &plugin.arguments, lock),
            None => start(plugin),
        };
        let Started { process, ends_with_us, mut input, mut output } = started.map_err(|_| PluginError::Missing)?;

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
        let connection = Self {
            process,
            questions,
            waiting,
            next: AtomicU64::new(0),
            answered: Mutex::new(Instant::now()),
            ends_with_us,
        };
        threads.map_err(|_| PluginError::Missing)?;
        match greeting.recv_timeout(START_LIMIT) {
            Ok(Ok(FromPlugin::Hello { version })) if version == plugin.version => Ok(connection),
            Ok(Ok(FromPlugin::Hello { .. })) => Err(PluginError::OtherVersion),
            Err(RecvTimeoutError::Timeout) => Err(PluginError::TooSlow),
            _ => Err(PluginError::Broken),
        }
    }

    fn ask<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        question: &impl Serialize,
        silence: Duration,
        wish: &dyn Fn() -> Wish,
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
            self.wait(id, &answers, silence, wish, on_part)
        } else {
            Err(Broken::Error(PluginError::Broken))
        };
        if let Some(waiting) = &mut *self.waiting() {
            *self.answered.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
            waiting.remove(&id);
        }
        result
    }

    /// How long it still may live without a question. `None` when it is gone, or was ended now.
    fn idle_left(&self) -> Option<Duration> {
        let mut open = self.waiting();
        let since = self.answered.lock().unwrap_or_else(PoisonError::into_inner).elapsed();
        let left = if open.as_ref()?.is_empty() { IDLE_LIMIT.saturating_sub(since) } else { IDLE_LIMIT };
        if left.is_zero() {
            // Whoever asks from now on gets a new program.
            *open = None;
            self.kill();
            return None;
        }
        Some(left)
    }

    fn wait<P: DeserializeOwned, A: DeserializeOwned>(
        &self,
        id: u64,
        answers: &Receiver<FromPlugin>,
        silence: Duration,
        wish: &dyn Fn() -> Wish,
        on_part: &mut dyn FnMut(P),
    ) -> Result<A, Broken> {
        let broken = |_| Broken::Error(PluginError::Broken);
        let mut heard = Instant::now();
        let mut stopped: Option<Instant> = None;
        let mut last = Wish::GoOn;
        loop {
            let now = if stopped.is_some() { Wish::Stop } else { wish() };
            if now != last {
                last = now;
                let message = match now {
                    Wish::Stop => {
                        stopped = Some(Instant::now());
                        ToPlugin::Cancel { id }
                    }
                    _ => ToPlugin::Rest { id, rests: now == Wish::Rest },
                };
                // An error means the program is gone, which the next step sees.
                let _ = self.questions.send(message);
            }
            if now == Wish::Rest {
                // One that stands still has nothing to say.
                heard = Instant::now();
            }
            let (since, limit) = stopped.map_or((heard, silence), |at| (at, CANCEL_LIMIT));
            let left = limit.saturating_sub(since.elapsed());
            match answers.recv_timeout(left.min(LOOK)) {
                Ok(FromPlugin::Done { .. } | FromPlugin::Failed { .. }) if stopped.is_some() => {
                    return Err(Broken::Error(PluginError::Stopped));
                }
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
        // SAFETY: the handle is ours and open. An error means it has ended already.
        let _ = unsafe { TerminateProcess(HANDLE(self.process.as_raw_handle()), 1) };
    }

    fn wanted_too_much(&self) -> bool {
        matches!(&self.ends_with_us, EndsWithUs::Locked(job) if job.wanted_too_much())
    }

    /// Opens `handles` a second time for the program, and returns their numbers there.
    fn give(&self, handles: &[BorrowedHandle]) -> io::Result<Vec<u64>> {
        let give = |handle: &BorrowedHandle| {
            let mut given = HANDLE::default();
            // SAFETY: both processes and `handle` are open. The new handle belongs to the program and dies with it.
            unsafe {
                DuplicateHandle(
                    GetCurrentProcess(),
                    HANDLE(handle.as_raw_handle()),
                    HANDLE(self.process.as_raw_handle()),
                    &mut given,
                    0,
                    false,
                    DUPLICATE_SAME_ACCESS,
                )?;
            }
            Ok(given.0 as u64)
        };
        handles.iter().map(give).collect()
    }

    fn waiting(&self) -> MutexGuard<'_, Option<HashMap<u64, Sender<FromPlugin>>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Ends the program some time after its last answer. It is not trusted to do that itself.
fn end_when_idle(running: &Arc<Connection>) {
    let running = Arc::downgrade(running);
    let watch = move || {
        while let Some(left) = running.upgrade().and_then(|running| running.idle_left()) {
            thread::sleep(left);
        }
    };
    let _ = thread::Builder::new().name("plugin idle".into()).spawn(watch);
}

/// Hands each answer to the one who asked, until the program ends or sends rubbish.
fn read_answers(output: &mut impl Read, waiting: &Waiting) {
    let lock = || waiting.lock().unwrap_or_else(PoisonError::into_inner);
    let mut stray = 0;
    while stray < MOST_STRAY {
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
            stray = 0;
            let _ = sender.send(message);
        } else {
            // Nobody waits any more after a limit.
            stray += 1;
        }
    }
    *lock() = None;
}

fn start(plugin: &Plugin) -> io::Result<Started> {
    let mut child = Command::new(&plugin.program)
        .args(&plugin.arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(io::ErrorKind::BrokenPipe.into());
    };
    let job = end_with_us(&child, plugin.frees_programs).inspect_err(|_| _ = child.kill())?;
    Ok(Started {
        process: child.into(),
        ends_with_us: EndsWithUs::Free { _job: job },
        input: Box::new(input),
        output: Box::new(output),
    })
}

fn start_locked(program: &Path, arguments: &[OsString], lock: &Lock) -> io::Result<Started> {
    let started = locked::start(program, arguments, lock)?;
    Ok(Started {
        process: started.process,
        ends_with_us: EndsWithUs::Locked(started.job),
        input: Box::new(started.input),
        output: Box::new(started.output),
    })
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
