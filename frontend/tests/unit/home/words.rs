use super::*;

#[test]
fn the_age_never_disagrees_with_the_reason() {
    let now = SystemTime::now();
    let ago = |hours: u64| now.checked_sub(std::time::Duration::from_secs(hours * 3600));
    assert_eq!(age(ago(36), now, &Reason::Edited(When::DaysAgo(2))), "2 d");
    assert_eq!(age(ago(30), now, &Reason::Edited(When::Yesterday)), "1 d");
    assert_eq!(age(ago(3), now, &Reason::Opened(When::Today)), "3 h");
}
