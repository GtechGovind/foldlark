use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::ui::text::{number, size, t, t_with};

/// Each text by its key. Fails when a file cannot be read or has a key twice.
fn all(files: &[&str]) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for file in files {
        let texts = serde_json::from_str::<Texts>(file).unwrap();
        // A map keeps only the last of two texts with the same key.
        let written = file.lines().filter(|line| line.trim_start().starts_with('"')).count();
        assert_eq!(written, texts.len(), "a key is there twice in the file of {:?}", texts.keys().next());
        for (key, text) in texts {
            assert!(all.insert(key.clone(), text).is_none(), "{key} is there twice");
        }
    }
    all
}

/// What is filled in, such as "{}" and "{day}".
fn gaps(text: &str) -> Vec<&str> {
    let mut gaps: Vec<_> =
        text.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(gap, _)| gap).collect();
    gaps.sort_unstable();
    gaps
}

#[test]
fn every_language_has_every_text_with_the_same_gaps() {
    let english = all(&ENGLISH);
    let german = all(&GERMAN);
    // These two are not part of the app itself: the command for terminals and the page on the phone.
    for (english, german) in [
        (
            include_str!("../../../../assets/languages/en-command-line.json"),
            include_str!("../../../../assets/languages/de-command-line.json"),
        ),
        (
            include_str!("../../../../assets/languages/en-phone.json"),
            include_str!("../../../../assets/languages/de-phone.json"),
        ),
    ] {
        compare(&all(&[english]), &all(&[german]));
    }
    compare(&english, &german);
}

/// Says which texts are missing, all at once.
fn compare(english: &BTreeMap<String, String>, german: &BTreeMap<String, String>) {
    let keys = |texts: &BTreeMap<String, String>| texts.keys().cloned().collect::<BTreeSet<_>>();
    let missing: Vec<_> = keys(english).difference(&keys(german)).cloned().collect();
    let extra: Vec<_> = keys(german).difference(&keys(english)).cloned().collect();
    assert!(missing.is_empty(), "add these to assets/languages/de-*.json: {missing:#?}");
    assert!(extra.is_empty(), "no English text for {extra:#?}");
    for (key, text) in english {
        assert_eq!(gaps(text), gaps(&german[key]), "{key}");
        assert!(!text.is_empty() && !german[key].trim().is_empty(), "{key}");
    }
}

#[gpui::test]
fn texts_numbers_and_sizes_change_at_once(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        set(Language::German, cx);
        assert_eq!(
            (t("window.home"), t_with("window.items.many", number(12_345))),
            ("Start", "12.345 Elemente".into())
        );
        assert_eq!(size(1536), "1,5 KB");
        set(Language::Automatic, cx);
        assert_eq!((t("window.home"), size(1536)), ("Home", "1.5 KB".into()));
        cx.set_global(WindowsLanguages(vec!["de-DE".into()]));
        set(Language::Automatic, cx);
        assert_eq!(t("window.home"), "Start");
        set(Language::English, cx);
    });
}
