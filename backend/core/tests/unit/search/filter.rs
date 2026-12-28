use super::*;
use crate::search::Words;

const NOW: u32 = 1_800_000_000;

fn fits(typed: &str, name: &str, size: u64, age: u32) -> bool {
    Words::parse(typed).unwrap().filter().unwrap().fits(name.as_bytes(), false, size, NOW - age, NOW)
}

#[test]
fn kind_size_and_date_narrow_a_search() {
    assert!(
        fits("type:photo", "a.jpeg", 1, 0) && !fits("type:photo", "a.txt", 1, 0) && !fits("type:photo", "jpg", 1, 0)
    );
    assert!(fits("type:.PDF", "a.pdf", 1, 0) && fits("Type:File", "a", 1, 0) && !fits("type:folder", "a", 1, 0));
    assert!(!fits("type:app", "a.exe", 1, 0), "apps are not files");
    assert!(fits("size:>10mb", "a", (10 << 20) + 1, 0) && !fits("size:>10mb", "a", 10 << 20, 0));
    assert!(fits("size:<1kb size:>5", "a", 6, 0) && !fits("size:<1kb size:>5", "a", 5, 0));
    assert!(fits("changed:week", "a", 1, 6 * DAY) && !fits("changed:week", "a", 1, 8 * DAY));
    let folder = |typed| Words::parse(typed).unwrap().filter().unwrap().fits(b"a", true, 0, 0, NOW);
    assert!(folder("type:folder") && !folder("size:<1gb"), "a folder has no size");
}

#[test]
fn a_filter_that_is_not_finished_changes_nothing() {
    for typed in
        ["size:", "size:>", "changed:we", "date:", "date:202", "date:>2024-", "type:", "ext:.", "tag:", "path:"]
    {
        assert_eq!(Words::parse(typed), None, "{typed}");
    }
}

#[test]
fn a_value_that_makes_no_sense_is_a_mistake_and_the_rest_still_counts() {
    let mistake = |typed: &str| Words::parse(typed).unwrap().mistake().cloned();
    for typed in ["size:>x", "size:10", "size:>99999999999tb", "size:mb"] {
        assert_eq!(mistake(typed), Some(Mistake::Size), "{typed}");
        assert_eq!(Words::parse(typed).unwrap().place(b"a"), None, "alone it finds nothing");
    }
    assert_eq!(mistake("date:2024-13"), Some(Mistake::Date));
    assert_eq!(mistake("regex:(a"), Some(Mistake::Pattern));
    assert_eq!(mistake("siz:>1mb a"), Some(Mistake::Filter("siz".into())));
    assert_eq!(mistake("size:>10m kind:photo report"), None);
    assert!(Words::parse("report size:x").unwrap().place(b"report").is_some());
}

#[test]
fn second_names_mean_the_same() {
    assert!(fits("kind:photo", "a.jpeg", 1, 0) && !fits("kind:photo", "a.txt", 1, 0));
    assert!(fits("ext:pdf", "a.pdf", 1, 0) && fits("ext:*.PDF", "a.pdf", 1, 0) && !fits("ext:pdf", "pdf", 1, 0));
    assert!(fits("kind:photo ext:png", "a.png", 1, 0) && !fits("kind:photo ext:png", "a.jpg", 1, 0));
    assert!(fits("date:week", "a", 1, 6 * DAY) && !fits("date:week", "a", 1, 8 * DAY));
}

#[test]
fn a_date_begins_when_the_day_of_the_user_does() {
    // Half past midnight on May 31st, two hours ahead of world time.
    let time = 1_717_108_200;
    let fits = |typed: &str| Words::parse(typed).unwrap().on_clock(7200).fits(b"a", false, 1, time, NOW).is_some();
    assert!(fits("date:2024-05-31") && fits("date:2024-05") && fits("date:2024"));
    assert!(!fits("date:2024-05-30") && !fits("date:>2024-05") && fits("date:>2024-04") && fits("date:<2024-06"));
    assert!(fits("date:>2024-05-01 date:<2024-06-01"));
    let unknown = Words::parse("date:<2024").unwrap().fits(b"a", false, 1, 0, NOW);
    assert_eq!(unknown, None, "nobody knows its date");
}

#[test]
fn the_kind_comes_from_the_ending() {
    assert_eq!(Media::of("IMG.JPG"), Some(Media::Photo));
    assert_eq!(Media::of("song.flac"), Some(Media::Music));
    assert_eq!(Media::of("jpg"), None);
}
