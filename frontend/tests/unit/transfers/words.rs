use super::*;

#[test]
fn values_with_brackets_do_not_move_the_others() {
    assert_eq!(fill("transfers.joined", &[&"a{}b", &"c"]), "a{}b, c");
}

#[test]
fn times_are_short() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * DAY);
    let before = |seconds| now - Duration::from_secs(seconds);
    assert_eq!(ago(before(5), now), "Just now");
    assert_eq!(ago(before(6 * MINUTE), now), "6 min ago");
    assert_eq!(ago(before(3 * DAY), now), "3 days ago");
    assert_eq!(changed(Some(before(3 * HOUR + 5 * MINUTE)), now), "Changed 3 h 5 min ago");
    assert_eq!(changed(Some(now), now), "Changed just now");
    assert_eq!(changed(Some(before(12 * DAY + 4 * HOUR)), now), "Changed 12 days ago");
    assert_eq!(ago(before(DAY), now), "1 day ago");
    // A clock that is behind must not make it crash.
    assert_eq!(ago(now + Duration::from_secs(DAY), now), "Just now");
    assert_eq!(left(Duration::from_secs(110)), "about 2 min left");
}

#[test]
fn every_code_of_the_engine_has_words() {
    for key in super::super::errors::ERRORS {
        assert_ne!(t(key), key);
    }
    assert_eq!(error("something new"), t("transfers.error.failed"));
    assert_ne!(error("disk_full"), error("something new"));
}

#[test]
fn days_follow_the_users_time() {
    let noon = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * DAY + 12 * HOUR);
    let days = [0, 1, 5].map(|days| day(noon - Duration::from_secs(days * DAY), noon, 0));
    assert_eq!(days[..2], ["Today", "Yesterday"]);
    assert!(!days[2].is_empty() && days[2] != "Today");
    // Shortly before midnight is yesterday, even a few minutes later.
    let midnight = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * DAY);
    assert_eq!(day(midnight - Duration::from_secs(60), midnight + Duration::from_secs(60), 0), "Yesterday");
}

#[test]
fn a_download_says_how_much_and_what_is_not_known() {
    let words = |files, bytes, is_partial| download(&Download { files, bytes, is_partial });
    assert_eq!(words(1, 3 << 30, false), "It is only online, and 3.0 GB must be downloaded.");
    assert_eq!(words(1200, 3 << 30, false), "1,200 files are only online, and 3.0 GB must be downloaded.");
    assert!(words(5, 3 << 30, true).contains("At least 3.0 GB"));
    let unknown = words(0, 0, true);
    assert!(unknown.contains("not known") && !unknown.contains(|sign: char| sign.is_ascii_digit()));
}
