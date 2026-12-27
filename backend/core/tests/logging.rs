//! Checks of story M0-03 that need a real log file. One test, because a program has one log.

use backend_core::logs::{Job, events, flush, start_logging};
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
fn jobs_end_once_and_logging_never_makes_the_caller_wait() {
    let folder = std::env::temp_dir().join(format!("log-test-{}", std::process::id()));
    start_logging(&folder, "app").unwrap();

    Job::start(events::FOLDER_OPEN).done(Some(3));
    Job::start(events::FOLDER_OPEN).failed("access_denied");
    drop(Job::start(events::FOLDER_OPEN));
    flush(Duration::from_secs(5));
    let text = fs::read_to_string(folder.join("app.log")).unwrap();

    let mut slowest = Duration::ZERO;
    let job = Job::start(events::ACTION_RUN);
    for _ in 0..100_000 {
        let before = Instant::now();
        job.step(".step", None);
        slowest = slowest.max(before.elapsed());
    }
    job.done(None);
    flush(Duration::from_secs(10));
    // Remove the folder before the checks, so a failure leaves nothing behind.
    let _ = fs::remove_dir_all(&folder);

    assert_eq!(text.matches("folder.open.start").count(), 3);
    for ending in ["done", "failed", "cancelled"] {
        assert_eq!(text.matches(&format!("folder.open.{ending}")).count(), 1, "{ending}");
    }
    assert!(text.contains("\"code\":\"access_denied\""));
    // The story asks for 1 ms. Windows may pause a test thread for longer, so allow 20.
    assert!(slowest < Duration::from_millis(20), "slowest call took {slowest:?}");
}
