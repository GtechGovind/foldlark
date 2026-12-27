use super::*;

#[test]
fn the_head_speaks_plainly() {
    let facts = FolderFacts { shown: 1, ..Default::default() };
    assert_eq!(folder_texts(facts), ["1 item"]);
    let facts = FolderFacts {
        shown: 14_000,
        filtered_out: 2,
        is_filtered: true,
        selected: 3,
        selected_size: 2048,
        ..Default::default()
    };
    assert_eq!(folder_texts(facts), ["3 of 14,000 selected, 2.0 KB", "2 hidden by the filter"]);
    assert_eq!(folder_texts(FolderFacts::default()), ["No items"]);
    assert_eq!(folder_texts(FolderFacts { is_loading: true, ..Default::default() }), ["Loading\u{2026}"]);
    let slow = FolderFacts { is_loading: true, waited: Some(6), ..Default::default() };
    assert_eq!(folder_texts(slow), ["Waiting, 6 s"]);
    assert_eq!(folder_texts(FolderFacts { shown: 1240, ..slow }), ["1,240 items so far"]);
    assert_eq!(folder_texts(FolderFacts { shown: 5, bin_size: 2048, ..Default::default() }), ["5 items, 2.0 KB"]);
    assert_eq!(folder_texts(FolderFacts { selected: 1, shown: 2, ..Default::default() }), ["1 of 2 selected"]);
}
