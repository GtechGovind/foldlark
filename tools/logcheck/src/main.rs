//! `cargo run -p logcheck -- <folder of stories> <log file> [copy-01 …]`
//!
//! Prints for each story pass, or the first line that does not match. Without names it checks all stories.

use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// Whether every story passes.
fn run() -> Result<bool, String> {
    let mut words = env::args().skip(1);
    let (Some(stories), Some(log)) = (words.next(), words.next()) else {
        return Err("usage: logcheck <folder of stories> <log file> [story, such as copy-01] …".into());
    };
    let asked: Vec<String> = words.collect();
    let log = fs::read_to_string(&log).map_err(|error| format!("cannot read the log: {error}"))?;
    let files = fs::read_dir(&stories).map_err(|error| format!("cannot read the stories: {error}"))?;
    let mut paths: Vec<_> = files.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let text: String = paths.iter().filter_map(|path| fs::read_to_string(path).ok()).collect::<Vec<_>>().join("\n");
    let all = logcheck::stories_in(&text);
    let chosen = if asked.is_empty() { all } else { asked.iter().map(String::as_str).collect() };
    if chosen.is_empty() {
        return Err("no story there promises log lines".into());
    }
    let mut passed = 0;
    for story in &chosen {
        let checked = match logcheck::proof_of(story, &text) {
            Some(proof) => logcheck::check(proof, &log),
            None => Err("no log lines promised".into()),
        };
        passed += usize::from(checked.is_ok());
        println!("{story}: {}", checked.map_or_else(|problem| problem, |()| "pass".into()));
    }
    println!("{passed} of {} pass", chosen.len());
    Ok(passed == chosen.len())
}
