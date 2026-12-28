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
    for typed in ["size:", "size:>", "size:>x", "size:10", "size:>99999999999tb", "changed:we", "type:"] {
        assert_eq!(Words::parse(typed), None, "{typed}");
    }
}

#[test]
fn the_kind_comes_from_the_ending() {
    assert_eq!(Media::of("IMG.JPG"), Some(Media::Photo));
    assert_eq!(Media::of("song.flac"), Some(Media::Music));
    assert_eq!(Media::of("jpg"), None);
}
