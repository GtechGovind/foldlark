//! Runs the parts that other programs add to Windows' file manager, so that they never run inside the app.
//! What it does and may touch is in `README.md`.

#![windows_subsystem = "windows"]

mod add_ons;
mod classic;
mod cloud;
mod command;
mod entries;
mod files;
mod jobs;
mod kinds;
mod listing;
mod looks;
mod modern;
mod page;
mod pictures;
mod rules;
mod send_to;
#[cfg(test)]
#[path = "../tests/unit/test_files.rs"]
mod test_files;
mod threads;
mod verbs;
mod windows_of_others;

use std::path::Path;

use backend_system::shell::Verb;
use plugin_api::{
    Reply,
    shell::{Ask, Choice, Target},
};

fn main() -> std::io::Result<()> {
    threads::keep_alive();
    plugin_api::serve("shell-host", answer)
}

fn answer(question: Ask, reply: &Reply) -> Result<(), &'static str> {
    match question {
        Ask::Menu { target, skip, one_by_one } => listing::menu(&target, &skip, one_by_one, reply),
        Ask::Run { target, choice } => threads::wait_for(move || run(&target, &choice)),
        Ask::SendPlaces => {
            let places = threads::wait_for(send_to::places)?;
            reply.part(&places);
            Ok(())
        }
        Ask::Looks { files, edge } => looks::looks(files, edge, reply),
        Ask::Page { file, width, height } => page::page(file, width, height, reply),
        Ask::Verb { file, verb } => threads::wait_for(move || run_verb(&file, &verb)),
        Ask::Send { files, to } => threads::wait_for(move || send_to::send(&files, &to)),
    }
}

/// Does what an entry stands for, and stays until the windows it opened are closed.
fn run(target: &Target, choice: &Choice) -> Result<(), &'static str> {
    match choice {
        Choice::Classic { class, number, label } => classic::run(class, target, *number, label)?,
        Choice::Command { class, way, label } => command::run(class, target, way, label)?,
        Choice::Verb { key, verb } => verbs::run(key, verb, target)?,
    }
    windows_of_others::wait_until_closed();
    Ok(())
}

fn run_verb(file: &Path, verb: &str) -> Result<(), &'static str> {
    let verb = Verb::named(verb).ok_or("failed")?;
    backend_system::shell::run_verb(file, verb).map_err(|error| error.code())?;
    windows_of_others::wait_until_closed();
    Ok(())
}

/// Why it did not work, as a short fixed code. The user's "no" to a question of Windows is no failure for the app.
fn reason(error: &windows::core::Error) -> &'static str {
    backend_system::shell::ShellError::from(error.clone()).code()
}
