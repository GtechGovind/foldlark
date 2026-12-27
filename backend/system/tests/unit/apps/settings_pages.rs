use super::*;

#[test]
fn every_page_is_listed_once_and_only_opens_settings() {
    // In order of code, so a second one would stand next to the first.
    assert!(SETTINGS_PAGES.is_sorted_by(|a, b| a.code < b.code));
    assert!(SETTINGS_PAGES.iter().all(|page| page.address.starts_with("ms-settings:")));
}
