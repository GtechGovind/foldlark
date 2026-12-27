use super::*;
use backend_core::actions::ACTIONS;
use backend_engine::search::SETTINGS_PAGES;
use std::time::Duration;

#[test]
fn every_page_and_reason_has_a_text() {
    for page in SETTINGS_PAGES {
        let name = page_name(page.code);
        assert!(name != page.code && !name.starts_with("search."), "{}", page.code);
    }
    for need in ACTIONS.iter().flat_map(|action| action.needs) {
        assert!(t(reason_key(*need)).contains(' '), "{need:?}");
    }
}

#[test]
fn dates_are_short() {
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
