use super::*;
use crate::search::{Detail, Inside, Media, Wanted, Words};

fn words(list: &[&str]) -> Inside {
    Inside::Words(list.iter().map(|word| (*word).into()).collect())
}

#[test]
fn everything_typed_is_read() {
    let all = Words::parse(r#"Annual type:photo artist:"Pink Floyd" camera:x report text: Two "exact Words" type:pdf"#);
    let all = all.unwrap();
    assert_eq!(all.text(), "annual report");
    assert_eq!(all.wanted(), Some(&Wanted::Media(Media::Photo)));
    assert_eq!(all.details(), [(Detail::Artist, "Pink Floyd".into()), (Detail::Camera, "x".into())]);
    assert_eq!(all.inside(), Some(&words(&["Two", "exact Words", "type:pdf"])));
    assert!(all.needs_files() && !Words::parse("a type:pdf").unwrap().needs_files());
    let pattern = Words::parse(r"pattern:fn \W+").unwrap();
    assert_eq!(pattern.inside(), Some(&Inside::Pattern(r"fn \W+".into())));
    assert!(Words::parse("text:").unwrap().inside().unwrap().is_empty());
    assert_eq!(Words::parse("artist:\"open quote").unwrap().details()[0].1, "open quote");
    // Letters of two bytes must not be cut.
    assert_eq!(Words::parse("ééé é:\"").unwrap().text(), "ééé é:\"");
}

#[test]
fn chips_change_the_text_and_the_text_is_the_search() {
    assert_eq!(with_filter("report", "type", Some("photo")), "type:photo report");
    assert_eq!(with_filter("type:photo report TYPE:pdf", "type", Some("music")), "type:music report");
    assert_eq!(with_filter("type:music  report", "type", None), "report");
    assert_eq!(with_filter("a text:b type:c", "changed", Some("week")), "changed:week a text:b type:c");
    assert_eq!(with_filter("", "type", Some("folder")), "type:folder ");
    assert_eq!(with_filter("live", "artist", Some("")), "live artist:", "the name comes right behind it");
    assert_eq!(filter_value("a type:Photo text:type:pdf", "type").as_deref(), Some("photo"));
    assert_eq!(filter_value("a", "type"), None);
}

#[test]
fn the_chip_for_inside_moves_the_words_there_and_back() {
    let inside = with_inside("budget type:pdf 2024", true);
    assert_eq!(inside, "type:pdf text:budget 2024");
    assert_eq!(with_inside(&inside, true), inside);
    assert_eq!(with_inside(&inside, false), "type:pdf budget 2024");
    assert_eq!(with_inside("", true), "text:");
    assert_eq!(with_inside("text:", false), "");
    assert_eq!(with_inside("pattern:a+", false), "a+");
}
