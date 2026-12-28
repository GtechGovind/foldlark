use std::path::Path;

use backend_core::{
    items::ItemKind,
    organise::{List, ListId, ListKind, MarkId, Marked, Organised, TagLook},
};

use super::{tags::*, *};
use crate::ui::text::t;

fn list(id: i64, name: &str, kind: ListKind) -> List {
    List { id: ListId(id), kind, name: name.into(), look: TagLook::default(), search: None }
}

#[test]
fn a_screen_reader_hears_tags_and_notes_but_no_collections() {
    let lists = vec![list(1, "Work", ListKind::Tag), list(2, "Trip", ListKind::Collection)];
    let item = Marked {
        id: MarkId(1),
        path: r"C:\a.txt".into(),
        kind: ItemKind::File,
        identity: None,
        is_gone: false,
        note: "call back".into(),
        lists: vec![ListId(1), ListId(2)],
    };
    let all = Organised::new(lists, vec![item]);
    let marks = all.of(Path::new(r"C:\a.txt")).unwrap();
    assert_eq!(spoken("a.txt", &all, marks), "a.txt, Work, has a note");
}

#[test]
fn items_are_counted_in_words() {
    assert_eq!([0, 1, 2000].map(count), ["0 items", "1 item", "2,000 items"]);
}

/// Looks through the source, because a missing key would only show when its screen is open.
#[test]
fn every_text_of_the_tools_is_in_the_language_file() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("tools");
    let mut found = 0;
    let files = std::fs::read_dir(&folder).unwrap().chain(std::fs::read_dir(folder.join("properties")).unwrap());
    for file in files.map(|entry| entry.unwrap().path()).filter(|path| path.is_file()) {
        let text = std::fs::read_to_string(file).unwrap();
        for key in text.split('"').filter(|part| part.starts_with("tools.") && !part.contains(char::is_whitespace)) {
            let key: &'static str = key.to_string().leak();
            assert_ne!(t(key), key, "{key} has no text");
            found += 1;
        }
    }
    assert!(found > 50);
}
