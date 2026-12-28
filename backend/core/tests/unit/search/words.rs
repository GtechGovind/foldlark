use super::*;

fn place(typed: &str, name: &str) -> Option<Place> {
    let name: String = name.chars().map(small_letter).collect();
    Words::parse(typed).unwrap().place(name.as_bytes())
}

#[test]
fn better_places_come_later() {
    assert_eq!(place("report", "Report.docx"), Some(Place::Exact));
    assert_eq!(place("report.docx", "Report.docx"), Some(Place::Exact));
    assert_eq!(place("annual  report", "Annual Report.docx"), Some(Place::Exact));
    assert_eq!(place("rep", "Report.docx"), Some(Place::NameStart));
    assert_eq!(place("report annual", "Report_annual_2.docx"), Some(Place::NameStart));
    assert_eq!(place("report", "Annual-report.docx"), Some(Place::WordStart));
    assert_eq!(place("report", "xreport report"), Some(Place::WordStart));
    assert_eq!(place("port", "Report.docx"), Some(Place::Inside));
    assert_eq!(place("report x", "Report.pdf"), None);
    assert_eq!(place("longer than the name", "a"), None);
    assert!(Place::Exact > Place::NameStart && Place::NameStart > Place::WordStart);
}

#[test]
fn every_language_and_mixed_capitals_match() {
    assert_eq!(place("ÜBER", "über.txt"), Some(Place::Exact));
    assert_eq!(place("отчёт", "Годовой ОТЧЁТ.pdf"), Some(Place::WordStart));
    assert_eq!(place("istanbul", "İSTANBUL.jpg"), Some(Place::Exact));
    assert_eq!(place("告", "報告書.txt"), Some(Place::Inside));
}

#[test]
fn nothing_typed_is_no_search() {
    assert_eq!(Words::parse("  \0 "), None);
}

#[test]
fn more_letters_or_words_narrow() {
    let words = |typed| Words::parse(typed).unwrap();
    assert!(words("report").narrows(&words("rep")));
    assert!(words("annual rep").narrows(&words("rep")));
    assert!(!words("re").narrows(&words("rep")));
    assert!(!words("annual").narrows(&words("rep")));
    assert!(words("rep type:pdf").narrows(&words("rep")));
    assert!(!words("rep").narrows(&words("rep type:pdf")));
    assert!(!words("rep type:doc").narrows(&words("rep type:pdf")));
}

#[test]
fn a_filter_alone_lets_every_name_through() {
    assert_eq!(place("type:pdf", "anything"), Some(Place::Inside));
    assert_eq!(Words::parse("type:pdf").unwrap().longest(), "");
}
