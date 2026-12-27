use super::*;
use std::cell::Cell;

#[test]
fn each_come_and_go_is_noticed_once() {
    // C alone, D added, nothing new, D removed. No real drive is touched.
    let answers = [0b100, 0b100, 0b1100, 0b1100, 0b100];
    let (asked, noticed) = (Cell::new(0), Cell::new(0));
    watch(
        &|| {
            asked.set(asked.get() + 1);
            answers[asked.get() - 1]
        },
        &|| asked.get() == answers.len(),
        &mut || noticed.set(noticed.get() + 1),
    );
    assert_eq!(noticed.get(), 3);
    assert!(CHECK * 2 < Duration::from_secs(1), "the story allows one second");
}
