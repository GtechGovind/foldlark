use super::*;
use std::time::Duration;

#[test]
fn a_time_of_today_is_a_clock_and_an_older_one_a_day() {
    let at = |hours: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(hours * 3600);
    let now = at(24 * 20_000 + 18);
    assert_eq!(when(Some(at(24 * 20_000 + 16)), now, 24 * 60), "16:24");
    assert_eq!(when(Some(at(24 * 20_000 - 5)), now, 0), "Yesterday");
    // On a clock two hours ahead, 23:00 is already the next day.
    assert_eq!(when(Some(at(24 * 20_000 - 1)), now, 7200), "01:00");
    // As in the lists of files. Day 20,000 was a Friday.
    assert_eq!(when(Some(at(24 * 19_998 + 9)), now, 0), "Wed 09:00");
    assert_eq!(when(Some(at(24 * 19_980)), now, 0), "14 Sep");
    assert_eq!(when(None, now, 0), "");
}

#[test]
fn a_card_tells_the_folder_and_the_time_or_its_reason() {
    let now = SystemTime::now();
    let (folder, reason) = ("Photos".into(), "Edited today".into());
    assert_eq!(line(&folder, &reason, now.checked_sub(Duration::from_secs(18 * 60)), now, 0), "Photos, 18 min ago");
    assert_eq!(line(&folder, &reason, None, now, 0), "Edited today");
}
