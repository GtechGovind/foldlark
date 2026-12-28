//! `undofold`: opens and controls the app from a terminal. A person starts it, not the app.

mod app;
mod texts;
mod words;

use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
    time::Duration,
};

use backend_core::{
    actions::ACTIONS,
    logs::{self, Job, events},
};
use backend_system::shell::{
    instance::{self, Ask},
    registry::Key,
    terminal_path,
};

use app::{App, Trouble};
use texts::{t, t_with};
use words::{Task, Wish};

/// The numbers a script gets. They never change their meaning.
const FAILED: u8 = 1;
const WRONG_WORDS: u8 = 2;
const NOT_FOUND: u8 = 3;
const NOT_NOW: u8 = 4;

fn main() -> ExitCode {
    let wish = match words::read(std::env::args_os().skip(1)) {
        Ok(wish) => wish,
        Err(wrong) => {
            complain(&format!("{}\n{}", wrong.text(), t("command.see_help")));
            return WRONG_WORDS.into();
        }
    };
    match wish {
        Wish::Help => say(t("command.help")),
        Wish::Version => say(&format!("undofold {}", env!("CARGO_PKG_VERSION"))),
        Wish::Actions => say(&actions()),
        Wish::Everywhere(on) => return be_found_everywhere(on),
        Wish::Special(place) => return show_special(&place),
        Wish::Do(task) => return carry_out(task),
    }
    ExitCode::SUCCESS
}

fn carry_out(task: Task) -> ExitCode {
    let data = instance::data_folder();
    // Without a place to write to, it works without logs.
    let _ = logs::start_logging(&data.path.join("logs"), "command-line");
    let done = App::new(data.name).and_then(|app| open_and_run(&app, task));
    logs::flush(Duration::from_millis(200));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(trouble) => {
            complain(&trouble.text());
            trouble.exit_code().into()
        }
    }
}

fn open_and_run(app: &App, task: Task) -> Result<(), Trouble> {
    let (mut item, just_opened) = (None, task.open.is_some());
    if let Some(ask) = task.open {
        let ask = logged(events::CLI_OPEN, || {
            let ask = words::look(ask)?;
            app.open(&ask)?;
            Ok(ask)
        })?;
        if let Ask::Select(path) | Ask::OpenIn { path, select: true, .. } = ask {
            item = Some(path);
        }
    }
    match task.run {
        Some(action) => logged(events::AUTOMATION_RUN, || app.run(action, item, just_opened)),
        None => Ok(()),
    }
}

fn logged<T>(event: &'static str, work: impl FnOnce() -> Result<T, Trouble>) -> Result<T, Trouble> {
    let job = Job::start(event);
    let result = work();
    match &result {
        Ok(_) => job.done(None),
        Err(trouble) => job.failed(trouble.code()),
    }
    result
}

/// Lets terminals find this copy of the command from every folder, or no longer. The setup program asks for this too.
fn be_found_everywhere(on: bool) -> ExitCode {
    // A copy that runs from a folder leaves Windows as it is.
    if on && instance::data_folder().is_portable {
        complain(t("command.path_portable"));
        return FAILED.into();
    }
    let changed = std::env::current_exe().map_err(windows::core::Error::from).and_then(|program| {
        let folder = program.parent().unwrap_or(&program);
        let root = Key::of_user();
        if on { terminal_path::add(&root, folder) } else { terminal_path::remove(&root, folder) }
    });
    if changed.is_err() {
        complain(t("command.path_failed"));
        return FAILED.into();
    }
    terminal_path::tell_windows();
    say(t(if on { "command.path_added" } else { "command.path_removed" }));
    ExitCode::SUCCESS
}

/// Only File Explorer can show it, such as the Control Panel.
fn show_special(place: &OsString) -> ExitCode {
    match backend_system::shell::open_in_file_explorer(place) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            complain(&t_with("command.not_found", place.display()));
            NOT_FOUND.into()
        }
    }
}

/// One action in each line: its name, and what it does.
fn actions() -> String {
    let longest = ACTIONS.iter().map(|action| action.short_name().len()).max().unwrap_or_default();
    let line = |name: &str, text: &str| format!("{name:longest$}  {text}");
    ACTIONS.iter().map(|action| line(action.short_name(), t(action.name))).collect::<Vec<_>>().join("\n")
}

impl Trouble {
    fn exit_code(&self) -> u8 {
        match self {
            Self::NotFound(_) => NOT_FOUND,
            Self::NotNow(_) => NOT_NOW,
            _ => FAILED,
        }
    }
}

/// Whoever reads may have stopped, as in `undofold --actions | more`. Then nothing is lost.
fn say(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

fn complain(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}
