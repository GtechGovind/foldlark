use super::*;

#[test]
fn values_with_brackets_do_not_move_the_others() {
    assert_eq!(fill("transfers.joined", &[&"a{}b", &"c"]), "a{}b, c");
}

#[test]
fn sizes_and_times_are_short() {
    assert_eq!((size(0), size(1536), size(1024 * 1024 - 1)), ("0 bytes".into(), "1.5 KB".into(), "1.0 MB".into()));
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * DAY);
    let before = |seconds| now - Duration::from_secs(seconds);
    assert_eq!(ago(before(5), now), "Just now");
    assert_eq!(ago(before(6 * MINUTE), now), "6 min ago");
    assert_eq!(ago(before(3 * DAY), now), "3 days ago");
    assert_eq!(changed(Some(before(3 * HOUR + 5 * MINUTE)), now), "Changed 3 h 5 min ago");
    assert_eq!(changed(Some(now), now), "Changed just now");
    assert_eq!(changed(Some(before(12 * DAY + 4 * HOUR)), now), "Changed 12 days 4 h ago");
    // A clock that is behind must not make it crash.
    assert_eq!(ago(now + Duration::from_secs(DAY), now), "Just now");
    assert_eq!(left(Duration::from_secs(110)), "about 2 min left");
}

#[test]
fn every_code_of_the_engine_has_words() {
    for key in ERRORS {
        assert_ne!(t(key), key);
    }
    assert_eq!(error("something new"), t("transfers.error.failed"));
    assert_ne!(error("disk_full"), error("something new"));
}
