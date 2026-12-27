//! The log lines that stories M1-14 and M1-15 promise. The log is one for each program, so a second copy of
//! this test program writes it alone.

use std::{fs, process::Command, time::Duration};

use backend_core::{logs, operations::conflicts::Answer};

use super::{
    test_place::{Place, all},
    *,
};

const CHILD: &str = "EXPLORER_TEST_LOG_FOLDER";

#[test]
fn a_question_and_an_undo_leave_their_lines_in_the_log() {
    let place = Place::new();
    if let Some(logs_at) = std::env::var_os(CHILD) {
        logs::start_logging(Path::new(&logs_at), "test").unwrap();
        let file = place.file("from/private name.txt", "new");
        place.file("to/private name.txt", "old");
        let to = place.path("to");
        place.run_with(Task::Copy { items: vec![file.clone()], to: to.clone() }, all(Answer::KeepBoth));
        place.run(Task::Move { items: vec![file], to: place.folder("other") });
        place.run(Task::Undo(None));
        logs::flush(Duration::from_secs(5));
        return;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "operations::log_tests::a_question_and_an_undo_leave_their_lines_in_the_log"])
        .env(CHILD, place.folder("logs"))
        .status()
        .unwrap();
    assert!(status.success());
    let log: String = fs::read_dir(place.path("logs"))
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    let mut rest = log.as_str();
    for event in [
        "operation.run.start",
        "operation.conflict.asked",
        "operation.conflict.answered",
        "operation.run.done",
        "undo.run.start",
        "operation.run.done",
        "undo.run.done",
    ] {
        let at = rest.find(&format!("\"{event}\"")).unwrap_or_else(|| panic!("{event} is missing in {log}"));
        rest = &rest[at + event.len()..];
    }
    assert!(!log.contains(".failed") && !log.contains("private") && !log.contains(".cancelled"));
}
