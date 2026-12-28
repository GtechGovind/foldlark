use super::*;

#[test]
fn only_the_work_of_others_counts() {
    let before = Times { all: 1000, idle: 500, own: 100 };
    let share = |idle: u64, own: u64| share_of_others(before, Times { all: 2000, idle: 500 + idle, own: 100 + own });
    assert!(share(1000, 0) == 0. && share(0, 1000) == 0.);
    assert!(share(500, 0) > BUSY && share(500, 400) < BUSY);
    assert_eq!(share_of_others(before, before), 0.);
}

#[test]
fn windows_answers() {
    let first = read().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let second = read().unwrap();
    assert!(second.all > first.all && second.idle <= second.all && second.own < second.all);
    // Either answer is right. It must only not fail.
    let _ = is_on_battery();
}
