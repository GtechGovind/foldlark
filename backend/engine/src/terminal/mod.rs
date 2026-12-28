//! A PowerShell inside the window. It goes along with the folder on screen while it waits for a command.

mod cells;
mod codes;
mod screen;

use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use backend_core::logs::{Job, events};
use backend_system::{
    shell::{Console, Pipes, ShellError, quoted},
    signal::wait_any,
};

use crate::{Cancel, Events, Running};
pub use backend_system::shell::History;
pub use cells::{Cell, Color, Line, Look};
use codes::{Reader, Said};
pub use screen::{Cursor, Screen};

/// A console takes what follows the escape sign at once as a part of the same key.
const AFTER_ESCAPE: Duration = Duration::from_millis(50);

/// What happened to a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The screen is another one. Said once until somebody looks.
    Changed,
    /// It did not start, with a short reason.
    Failed(&'static str),
    /// PowerShell has ended.
    Ended,
}

/// Cheap to clone. It runs until the job that [`open`] gave is dropped, or until PowerShell ends.
#[derive(Clone)]
pub struct Terminal {
    shared: Arc<Shared>,
    input: Sender<Input>,
}

struct Shared {
    state: Mutex<State>,
    /// Somebody was told that the screen changed, and has not looked yet.
    is_told: AtomicBool,
}

struct State {
    screen: Screen,
    /// PowerShell waits for a command. What runs in it must not get our text.
    waits: bool,
    /// Something was typed that is not sent yet.
    is_typing: bool,
    /// Where PowerShell was sent last.
    here: PathBuf,
    /// Where the window is.
    wanted: PathBuf,
}

enum Input {
    Text(Vec<u8>),
    Size(u16, u16),
}

/// Starts PowerShell in `folder`. Returns at once. What is typed before it is there comes after it.
pub fn open(folder: &Path, (columns, rows): (u16, u16), history: History) -> io::Result<(Terminal, Running<News>)> {
    let (input, waiting) = mpsc::channel();
    let state = State {
        screen: Screen::new(columns, rows),
        waits: false,
        is_typing: false,
        here: folder.to_owned(),
        wanted: folder.to_owned(),
    };
    let shared = Arc::new(Shared { state: Mutex::new(state), is_told: AtomicBool::new(false) });
    let terminal = Terminal { shared, input };
    let (own, folder) = (terminal.clone(), folder.to_owned());
    let running = Running::start("terminal", move |events, cancel| {
        let job = Job::start(events::TERMINAL_OPEN);
        match Console::open(&folder, columns, rows, history) {
            Ok((console, pipes)) => {
                job.done(None);
                // Without its threads it cannot be used, which looks like an early end.
                let _ = own.run(console, pipes, waiting, events, cancel);
                events.send(News::Ended);
            }
            Err(error) => {
                job.failed(error.code());
                events.send(News::Failed(error.code()));
            }
        }
    })?;
    Ok((terminal, running))
}

impl Terminal {
    /// Until PowerShell ends or nobody wants it any more.
    fn run(
        self,
        console: Console,
        pipes: Pipes,
        waiting: Receiver<Input>,
        events: &Events<News>,
        cancel: &Cancel,
    ) -> io::Result<()> {
        let stop = cancel.signal()?;
        let Pipes { mut output, input } = pipes;
        let console = Arc::new(console);
        let writer = {
            let console = Arc::downgrade(&console);
            move || write(&waiting, input, |columns, rows| Some(console.upgrade()?.resize(columns, rows)))
        };
        // It ends when the last terminal is dropped, or with the pipe.
        thread::Builder::new().name("terminal input".into()).spawn(writer)?;
        thread::scope(|scope| {
            let reader = thread::Builder::new().name("terminal output".into()).spawn_scoped(scope, || {
                let mut buffer = vec![0; 64 * 1024];
                let mut codes = Reader::default();
                while let Ok(count @ 1..) = output.read(&mut buffer) {
                    self.show(&buffer[..count], &mut codes, events);
                }
            });
            if reader.is_ok() {
                wait_any(&[console.ended(), stop.handle()], None);
            }
            // This ends what still runs in it, and then the output.
            drop(console);
            reader.map(drop)
        })
    }

    fn show(&self, output: &[u8], codes: &mut Reader, events: &Events<News>) {
        let mut state = self.state();
        let State { screen, waits, is_typing, .. } = &mut *state;
        codes.read(output, screen, &mut |said| match said {
            Said::Prompt => (*waits, *is_typing) = (true, false),
            Said::Answer(answer) => self.send(Input::Text(answer.into())),
        });
        self.go_along(&mut state);
        drop(state);
        if !self.shared.is_told.swap(true, Ordering::AcqRel) {
            events.send(News::Changed);
        }
    }

    /// Reads the screen, for drawing it.
    pub fn look<T>(&self, look: impl FnOnce(&Screen) -> T) -> T {
        // Before reading, so that a change in between is told again.
        self.shared.is_told.store(false, Ordering::Release);
        look(&self.state().screen)
    }

    /// Sends what was typed, with the codes of a terminal for the other keys.
    pub fn type_text(&self, text: &str) {
        let mut state = self.state();
        match text {
            // PowerShell clears its line then.
            "\u{1b}" => state.is_typing = false,
            _ => state.is_typing = true,
        }
        if text.contains(['\r', '\n']) {
            state.waits = false;
        }
        self.send(Input::Text(text.into()));
        self.go_along(&mut state);
    }

    /// Sends text from the clipboard. A line in the middle does not run by itself where PowerShell can prevent it.
    pub fn paste(&self, text: &str) {
        // Codes in a text from elsewhere could do what the user does not see.
        let clean: String =
            text.replace("\r\n", "\r").chars().map(|sign| if sign == '\n' { '\r' } else { sign }).collect();
        let clean: String = clean.chars().filter(|sign| !sign.is_control() || matches!(sign, '\r' | '\t')).collect();
        if clean.is_empty() {
            return;
        }
        let is_marked = self.state().screen.marks_paste;
        self.type_text(&if is_marked { format!("\u{1b}[200~{clean}\u{1b}[201~") } else { clean });
    }

    pub fn resize(&self, columns: u16, rows: u16) {
        self.state().screen.resize(columns, rows);
        self.send(Input::Size(columns, rows));
    }

    /// The window shows another folder. PowerShell goes there as soon as nothing runs and nothing is half typed.
    pub fn follow(&self, folder: &Path) {
        let mut state = self.state();
        state.wanted = folder.to_owned();
        self.go_along(&mut state);
    }

    fn go_along(&self, state: &mut State) {
        if !state.waits || state.is_typing || state.here == state.wanted {
            return;
        }
        state.here.clone_from(&state.wanted);
        // A name that is not valid text cannot be typed. PowerShell stays where it is then.
        if let Some(name) = state.wanted.to_str() {
            state.waits = false;
            // The space in front keeps it out of the user's history.
            self.send(Input::Text(format!(" Set-Location -LiteralPath '{}'\r", quoted(name)).into()));
        }
    }

    fn send(&self, input: Input) {
        // PowerShell may have ended. Then there is nobody to type to.
        let _ = self.input.send(input);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.shared.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Writes to the console on a thread of its own, because a busy program may not read for a while.
fn write(
    waiting: &Receiver<Input>,
    mut input: impl Write,
    resize: impl Fn(u16, u16) -> Option<Result<(), ShellError>>,
) {
    while let Ok(next) = waiting.recv() {
        let goes_on = match next {
            Input::Text(text) => {
                let written = input.write_all(&text).is_ok();
                if text == b"\x1b" {
                    thread::sleep(AFTER_ESCAPE);
                }
                written
            }
            // The next size may fit again, so only the end of the console counts.
            Input::Size(columns, rows) => resize(columns, rows).is_some(),
        };
        if !goes_on {
            return;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/terminal.rs"]
mod tests;
