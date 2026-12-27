use super::*;

#[test]
fn the_status_bar_speaks_plainly() {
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
    assert_eq!(folder_texts(facts), ["14,000 items", "2 hidden by the filter", "3 selected, 2.0 KB"]);
    assert_eq!(folder_texts(FolderFacts::default()), ["No items"]);
    assert_eq!(folder_texts(FolderFacts { is_loading: true, ..Default::default() }), ["Loading\u{2026}"]);
    assert_eq!(folder_texts(FolderFacts { selected: 1, shown: 1, ..Default::default() }), ["1 item", "1 selected"]);
    assert_eq!(count("window.jobs.one", "window.jobs.many", 0), None);
    assert_eq!(count("window.jobs.one", "window.jobs.many", 1).as_deref(), Some("1 job running"));
}
