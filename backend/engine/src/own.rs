//! Runs the commands that people added themselves, and prints lists.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Child,
    thread,
    time::{Duration, SystemTime},
};

use backend_core::{
    actions::own::OwnCommand,
    items::ItemPath,
    logs::{Job, events},
};
use backend_system::shell::{ShellError, Verb, run_verb, start_program};

use crate::{Cancel, Running, shell::Shell};

/// Programs of one command that run at the same time.
const AT_ONCE: usize = 8;
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// A printed list is not needed any longer than this.
const KEEP_PRINTED: Duration = Duration::from_secs(24 * 60 * 60);

impl Shell {
    /// Starts the program of `command`, once or once for each item. Sends an error code for each start that failed.
    ///
    /// Dropping the job starts no more programs, and those that run go on.
    pub fn run_own(
        &self,
        command: OwnCommand,
        items: Vec<ItemPath>,
        folder: PathBuf,
    ) -> io::Result<Running<&'static str>> {
        Running::start("own command", move |events, cancel| {
            let job = Job::start(events::BATCH_RUN);
            let starts = match command.starts(&items, &folder) {
                Ok(starts) => starts,
                Err(problem) => {
                    events.send(problem.code());
                    return job.failed(problem.code());
                }
            };
            let (mut running, mut started, mut failed) = (Vec::new(), 0, None);
            for arguments in starts {
                if !wait_for_room(&mut running, cancel) {
                    return;
                }
                match start_program(Path::new(command.program.trim()), &arguments, &folder) {
                    Ok(program) => {
                        running.push(program);
                        started += 1;
                    }
                    Err(reason) => {
                        events.send(reason.code());
                        failed = Some(reason);
                        if matches!(reason, ShellError::NotFound | ShellError::NeedsAdmin) {
                            // It would be the same for all others.
                            break;
                        }
                    }
                }
            }
            match failed {
                Some(reason) => job.failed(reason.code()),
                None => job.done(Some(started)),
            }
        })
    }

    /// Prints a text with the app that Windows uses for text files. Sends an error code when that failed.
    pub fn print_text(&self, text: String) -> io::Result<Running<&'static str>> {
        Running::start("print", move |events, _| {
            let printed = write_for_print(&std::env::temp_dir().join("Undofold"), &text)
                .map_err(ShellError::from)
                .and_then(|file| run_verb(&file, Verb::Print));
            if let Err(reason) = printed
                && reason != ShellError::Cancelled
            {
                events.send(reason.code());
            }
        })
    }
}

/// False when the job was stopped.
fn wait_for_room(running: &mut Vec<Child>, cancel: &Cancel) -> bool {
    loop {
        // One that cannot be asked is not waited for.
        running.retain_mut(|program| matches!(program.try_wait(), Ok(None)));
        if cancel.is_stopped() {
            return false;
        }
        if running.len() < AT_ONCE {
            return true;
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// The app that prints reads the file later, so it stays for a while. Old ones are removed here.
fn write_for_print(folder: &Path, text: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let now = SystemTime::now();
    for file in fs::read_dir(folder)?.flatten() {
        let is_old = file
            .metadata()
            .and_then(|data| data.modified())
            .is_ok_and(|time| now.duration_since(time).is_ok_and(|age| age > KEEP_PRINTED));
        if is_old && file.file_name().to_string_lossy().starts_with("list-") {
            let _ = fs::remove_file(file.path());
        }
    }
    let number = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = folder.join(format!("list-{number}.txt"));
    // With this mark, every app reads all letters right.
    fs::write(&path, format!("\u{feff}{text}"))?;
    Ok(path)
}

#[cfg(test)]
#[path = "../tests/unit/own.rs"]
mod tests;
