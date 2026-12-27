use super::*;
use std::thread::sleep;

fn job(id: &str, ms: u64) -> Job<u64> {
    let work = move || {
        sleep(Duration::from_millis(ms));
        ms
    };
    Job { id: id.into(), ask: Box::new(work) }
}

fn ask(jobs: Vec<Job<u64>>, limit: u64) -> Vec<(usize, Option<u64>)> {
    let mut answers = Vec::new();
    ask_all(jobs, Duration::from_millis(limit), &|| true, &mut |at, answer| answers.push((at, answer)));
    answers
}

#[test]
fn quick_answers_keep_their_order() {
    let answers = ask(vec![job("a", 40), job("b", 0), job("c", 20), job("d", 400)], 3000);
    assert_eq!(answers, [(0, Some(40)), (1, Some(0)), (2, Some(20)), (3, Some(400))]);
}

#[test]
fn a_slow_one_is_left_out_and_not_asked_twice() {
    let started = Instant::now();
    assert_eq!(ask(vec![job("slow", 1500), job("quick", 0)], 300), [(1, Some(0)), (0, None)]);
    // It still works on the first question.
    assert_eq!(ask(vec![job("slow", 0)], 300), [(0, None)]);
    assert!(started.elapsed() < Duration::from_millis(1400));
    sleep(Duration::from_millis(1500));
    assert_eq!(ask(vec![job("slow", 0)], 300), [(0, Some(0))]);
}

#[test]
fn a_crash_of_one_thread_does_not_hold_the_others() {
    let broken = Job { id: "broken".into(), ask: Box::new(|| panic!("on purpose")) };
    assert_eq!(ask(vec![broken, job("good", 0)], 300), [(1, Some(0)), (0, None)]);
}

#[test]
fn nobody_waits_for_answers_that_are_not_wanted() {
    let started = Instant::now();
    let is_wanted = || started.elapsed() < Duration::from_millis(100);
    ask_all(vec![job("unwanted", 600)], LIMIT, &is_wanted, &mut |_, _| panic!("not wanted"));
    assert!(started.elapsed() < Duration::from_millis(400));
}
