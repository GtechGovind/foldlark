use miniz_oxide::deflate::compress_to_vec_zlib;

use super::*;
use crate::samples;

fn contents(file: Vec<u8>) -> Vec<String> {
    let store = Store::new(file, "").unwrap();
    store.pages().iter().map(|page| String::from_utf8(store.content(page)).unwrap().trim().to_owned()).collect()
}

#[test]
fn pages_come_in_order_with_what_they_take_over() {
    let store = Store::new(samples::pdf(&["one", "two", "three"]), "").unwrap();
    let pages = store.pages();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[2].area, [0., 0., 200., 100.]);
    assert!(pages[2].resources.contains_key("Font"));
    assert!(String::from_utf8(store.content(&pages[1])).unwrap().contains("(two)"));
}

#[test]
fn objects_in_streams_are_found() {
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        // The objects 2 and 4 are in here.
        samples::stream(
            "/Type/ObjStm/N 2/First 9/Filter/FlateDecode",
            &compress_to_vec_zlib(
                b"2 0 4 46 <</Type/Pages/Kids[4 0 R]/Count 1/Rotate 90>> <</Type/Page/Contents 5 0 R>>",
                6,
            ),
        ),
        samples::stream("", b"never"),
        b"null".to_vec(),
        samples::stream("", b"inside"),
    ];
    let mut file = samples::pdf_of(&objects, "");
    // They are numbered from 1, but this one holds the second.
    let at = memchr::memmem::find(&file, b"2 0 obj").unwrap();
    file[at] = b'9';
    let at = memchr::memmem::find(&file, b"4 0 obj").unwrap();
    file[at] = b'8';
    assert_eq!(contents(file.clone()), ["inside"]);
    assert_eq!(Store::new(file, "").unwrap().pages()[0].turns, 1);
}

#[test]
fn a_changed_file_shows_its_newest_part() {
    let mut file = samples::pdf_of(&samples::pages(&["old"]), "");
    file.extend(b"5 0 obj\n");
    file.extend(samples::stream("", b"new"));
    file.extend(b"\nendobj\n");
    assert_eq!(contents(file), ["new"]);
}

#[test]
fn a_wrong_length_or_a_missing_table_do_not_matter() {
    let file = samples::pdf_of(&samples::pages(&["hello"]), "");
    let text = String::from_utf8(file).unwrap().replace("/Length 5", "/Length 9999");
    let cut = &text[..text.find("xref").unwrap()];
    assert_eq!(contents(cut.as_bytes().to_vec()), ["hello"]);
}

#[test]
fn circles_come_to_an_end() {
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[2 0 R 3 0 R 2 0 R]>>".to_vec(),
        b"3 0 R".to_vec(),
    ];
    assert!(contents(samples::pdf_of(&objects, "")).is_empty());
}
