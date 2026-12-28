use super::*;

#[test]
fn all_work_is_one_bar() {
    assert_eq!(all(&[]), TaskbarProgress::None);
    assert_eq!(all(&[Seen::Runs(None)]), TaskbarProgress::Busy);
    assert_eq!(all(&[Seen::Runs(Some(0.5)), Seen::Runs(None)]), TaskbarProgress::Part(250));
    assert_eq!(all(&[Seen::Runs(Some(1.)), Seen::Asks(0.5)]), TaskbarProgress::Waits(750));
    // Running work matters more than old bad news.
    assert_eq!(all(&[Seen::Failed, Seen::Runs(Some(0.1))]), TaskbarProgress::Part(100));
    assert_eq!(all(&[Seen::Failed]), TaskbarProgress::Problem);
}
