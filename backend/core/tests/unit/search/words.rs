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

#[test]
fn all_that_can_be_typed_goes_together() {
    let words = Words::parse(r#"Report *.pdf regex:20\d\d ext:pdf size:>1kb path:Work/old tag:"Tax 2024" tag:urgent"#);
    let words = words.unwrap();
    assert_eq!((words.text(), words.mistake()), ("report", None));
    assert_eq!(words.tags(), ["tax 2024", "urgent"]);
    let fits = |name: &str, size| words.fits(name.as_bytes(), false, size, 1, 2);
    assert_eq!(fits("report 2024.pdf", 2000), Some(Place::NameStart));
    assert!(fits("report 2024.pdf", 10).is_none() && fits("report.pdf", 2000).is_none());
    assert!(fits("report 2024.pdf.txt", 2000).is_none() && fits("2024.pdf", 2000).is_none());
    assert!(words.is_in(Path::new(r"C:\WORK\Old\more")) && !words.is_in(Path::new(r"C:\Work\new")));
    assert!(!words.is_plain() && !words.needs_files());
    // Without these a search is as before.
    let plain = Words::parse("report").unwrap();
    assert!(plain.is_plain() && plain.is_in(Path::new(r"C:\")) && !plain.has_paths());
}

#[test]
fn a_typing_mistake_counts_only_when_asked_and_comes_last() {
    let words = Words::parse("reprot").unwrap();
    assert_eq!(words.place(b"report.txt"), None);
    let nearly = words.nearly().unwrap();
    assert_eq!(nearly.place(b"report.txt"), Some(Place::Near));
    assert_eq!(nearly.place(b"my reprot.txt"), Some(Place::WordStart), "found as typed");
    assert!(Place::Near < Place::Inside && nearly.longest().is_empty() && nearly.nearly().is_none());
    for typed in ["cat", "2024", "type:pdf", "report text:tax", "*.pdf"] {
        assert!(Words::parse(typed).unwrap().nearly().is_none(), "{typed}");
    }
    let filtered = Words::parse("reprot ext:pdf").unwrap().nearly().unwrap();
    assert!(filtered.fits(b"report.txt", false, 1, 1, 1).is_none());
}

#[test]
fn a_search_goes_on_from_the_last_one_only_when_nothing_can_be_missing() {
    let narrows = |new: &str, old: &str| Words::parse(new).unwrap().narrows(&Words::parse(old).unwrap());
    assert!(narrows("a *.pdf", "a") && !narrows("a", "a *.pdf") && !narrows("*.pdfx", "*.pdf"));
    assert!(narrows("a path:work", "a path:wo") && !narrows("a path:wo", "a path:work"));
    assert!(!narrows("size:>1mb", "size:x"), "a mistake finds nothing");
    let words = Words::parse("report").unwrap();
    assert!(!words.nearly().unwrap().narrows(&words));
}
