use std::time::Duration;

use backend_core::logs::{self, Job, events};

use super::*;

const PROOF: &str = "folder.open.start\nfolder.open.first_rows ms<=30\nfolder.open.done\n!folder.open.failed\n";

fn line(event: &str, job: u32, ms: u32) -> String {
    format!("{{\"time\":\"t\",\"level\":\"info\",\"event\":\"{event}\",\"job\":{job},\"ms\":{ms}}}\n")
}

#[test]
fn a_good_log_passes_even_with_other_jobs_between() {
    let log = line("folder.open.start", 1, 0)
        + &line("folder.open.first_rows", 1, 20)
        + &line("drives.list.done", 2, 5)
        + &line("folder.open.done", 1, 40);
    assert_eq!(check(PROOF, &log), Ok(()));
}

#[test]
fn the_first_wrong_line_is_named() {
    let start = line("folder.open.start", 1, 0);
    assert_eq!(check(PROOF, ""), Err("missing: folder.open.start".into()));
    assert_eq!(check(PROOF, &start), Err("missing: folder.open.first_rows".into()));
    let slow = start.clone() + &line("folder.open.first_rows", 1, 31);
    assert_eq!(check(PROOF, &slow), Err("folder.open.first_rows: wanted ms<=30, got 31".into()));
}

#[test]
fn an_ending_of_another_job_does_not_count() {
    let log = line("folder.open.start", 1, 0) + &line("folder.open.first_rows", 1, 1) + &line("folder.open.done", 9, 1);
    assert_eq!(check(PROOF, &log), Err("missing: folder.open.done".into()));
}

#[test]
fn a_forbidden_line_fails() {
    let log = line("folder.open.start", 1, 0)
        + &line("folder.open.first_rows", 1, 1)
        + &line("folder.open.done", 1, 1)
        + &line("folder.open.failed", 2, 1);
    assert_eq!(check(PROOF, &log), Err("must not appear: folder.open.failed".into()));
}

#[test]
fn the_proof_comes_from_the_right_story() {
    let file = "## copy-01 A\n```log\na.start\n```\n## copy-02 B\nno log\n## copy-03 C\n```log\nc.start\n```\n";
    assert_eq!(proof_of("copy-01", file), Some("a.start\n"));
    assert_eq!(proof_of("copy-02", file), None);
    assert_eq!(proof_of("copy-03", file), Some("c.start\n"));
}

#[test]
fn every_story_with_a_proof_is_found() {
    let file =
        "# Milestone\n## copy-01 A\n```log\na.start\n```\n## copy-02 B\nno log\n## copy-03 C\n```log\nc.start\n```\n";
    assert_eq!(stories_in(file), ["copy-01", "copy-03"]);
}

/// The lines of the app itself, with a second window that opens later.
#[test]
fn the_life_of_the_app_proves_itself() {
    let folder = std::env::temp_dir().join(format!("logcheck-{}", std::process::id()));
    logs::start_logging(&folder, "app").unwrap();
    let life = Job::start(events::APP);
    logs::note(events::APP_LOG_READY);
    let first = life.first_part(events::APP_WINDOW);
    first.step(".first_frame", None);
    first.done(None);
    life.step(".ready", None);
    let later = Job::start(events::APP_WINDOW);
    later.step(".first_frame", None);
    later.done(None);
    life.step(".stop", None);
    life.done(None);
    logs::flush(Duration::from_secs(5));
    let log = std::fs::read_to_string(folder.join("app.log")).unwrap();
    let _ = std::fs::remove_dir_all(&folder);
    let proofs = [
        "app.start\napp.log.ready\napp.stop\n!app.crash.found",
        "app.start\napp.window.first_frame ms<=5000\napp.ready\n!app.start.failed",
        "app.start\napp.ready\napp.stop\n!app.failed",
    ];
    for proof in proofs {
        assert_eq!(check(proof, &log), Ok(()), "{log}");
    }
}
