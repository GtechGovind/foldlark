use super::*;
use backend_core::actions::ACTIONS;
use backend_engine::search::SETTINGS_PAGES;
use std::time::Duration;

#[test]
fn every_page_reason_and_key_has_a_text() {
    for page in SETTINGS_PAGES {
        let name = page_name(page.code);
        assert!(name != page.code && !name.starts_with("search."), "{}", page.code);
    }
    for need in ACTIONS.iter().flat_map(|action| action.needs) {
        assert!(t(reason_key(*need)).contains(' '), "{need:?}");
    }
    for keys in ACTIONS.iter().filter_map(|action| action.shortcut) {
        assert!(!shortcut(&keys).contains("search."), "{keys:?}");
    }
    let keys = Shortcut { ctrl: true, alt: false, shift: true, key: "pageup" };
    assert_eq!(shortcut(&keys), "Ctrl Shift Page Up");
    assert_eq!(shortcut(&Shortcut { shift: false, key: "k", ..keys }), "Ctrl K");
}

#[test]
fn sizes_and_dates_are_short() {
    assert_eq!(size(512), "512 bytes");
    assert_eq!(size(64 * 1024), "64 KB");
    assert_eq!(size(1024 * 1024 - 1), "1.0 MB");
    assert_eq!(size(5_500_000_000), "5.1 GB");
    let now = SystemTime::now();
    let ago = |minutes: u64| changed(now - Duration::from_secs(minutes * 60), now);
    assert_eq!(ago(0), "changed just now");
    assert_eq!(ago(60), "changed 1 hour ago");
    assert_eq!(ago(3 * 1_440), "changed 3 days ago");
    assert_eq!(changed(now + Duration::from_secs(9), now), "changed just now");
}

#[test]
fn the_matching_letters_are_marked() {
    let marked = |name: &'static str, typed| marks(name, typed).into_iter().map(|part| &name[part]).collect::<Vec<_>>();
    assert_eq!(marked("Annual report.pdf", "rep AN"), ["An", "rep"]);
    assert_eq!(marked("xreport Report", "report"), ["Report"], "the start of a word comes first");
    assert_eq!(marked("Годовой ОТЧЁТ.pdf", "отч"), ["ОТЧ"]);
    assert_eq!(marked("report", "repo port"), ["report"]);
    assert_eq!(marked("report", "x"), [""; 0]);
}
