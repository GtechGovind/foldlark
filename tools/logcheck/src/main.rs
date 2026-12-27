//! `cargo run -p logcheck -- M1-05 <log file>` prints pass, or the first line that does not match.

use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(story) => {
            println!("{story}: pass");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, String> {
    let mut words = env::args().skip(1);
    let (Some(story), Some(log)) = (words.next(), words.next()) else {
        return Err("usage: logcheck <story, such as M1-05> <log file>".into());
    };
    let log = fs::read_to_string(&log).map_err(|error| format!("cannot read the log: {error}"))?;
    let stories = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.context/stories");
    let files = fs::read_dir(stories).map_err(|error| format!("cannot read the stories: {error}"))?;
    let proof = files
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .find_map(|file| logcheck::proof_of(&story, &file).map(str::to_owned))
        .ok_or_else(|| format!("{story} has no log proof"))?;
    logcheck::check(&proof, &log).map_err(|problem| format!("{story}: {problem}"))?;
    Ok(story)
}
