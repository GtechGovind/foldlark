use super::*;

#[test]
fn the_head_speaks_plainly() {
    let facts = FolderFacts { shown: 1, ..Default::default() };
    assert_eq!(status(facts), "1 item");
    let filtered = FolderFacts { shown: 4, filtered_out: 10, ..Default::default() };
    assert_eq!(status(filtered), "4 of 14 shown");
    assert_eq!(status(FolderFacts { shown: 0, ..filtered }), "0 of 10 shown");
    let selected = FolderFacts { shown: 14_000, selected: 3, selected_size: 2048, ..filtered };
    assert_eq!(status(selected), "3 of 14,000 selected, 2.0 KB");
    assert_eq!(status(FolderFacts { selected: 1, shown: 2, ..Default::default() }), "1 of 2 selected");
    assert_eq!(status(FolderFacts::default()), "No items");
    assert_eq!(status(FolderFacts { is_failed: true, ..Default::default() }), "");
    assert_eq!(status(FolderFacts { is_loading: true, ..Default::default() }), "Loading\u{2026}");
    let slow = FolderFacts { is_loading: true, waited: Some(6), ..Default::default() };
    assert_eq!(status(slow), "Waiting, 6 s");
    assert_eq!(status(FolderFacts { shown: 1240, ..slow }), "1,240 items so far");
    assert_eq!(status(FolderFacts { shown: 5, bin_size: 2048, ..Default::default() }), "5 items, 2.0 KB");
}
