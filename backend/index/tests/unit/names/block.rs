use super::*;
use std::os::windows::ffi::OsStringExt;

#[test]
fn every_name_comes_back_exactly_also_after_a_copy() {
    let mut names: Vec<OsString> =
        ["ReadMe.TXT", "ÀÉ ß ẞ", "İstanbul ıI", "ΣΑΣ ς", "報告書.Pdf", "Kelvin \u{212A}", "ǅ", "a", "Ⅷ", "𐐀x"]
            .map(OsString::from)
            .into();
    names.push(OsString::from_wide(&[0x41, 0xD800, 0x42]));
    let mut block = NameBlock::default();
    let mut copy = NameBlock::default();
    for name in &names {
        block.push(name).unwrap();
    }
    for id in 0..names.len() as u32 {
        copy.push_from(&block, id);
    }
    for (id, name) in names.iter().enumerate() {
        assert_eq!(&block.exact(id as u32), name);
        assert_eq!(&copy.exact(id as u32), name);
    }
    assert_eq!(block.small(0), b"readme.txt");
    assert_eq!(copy.text, block.text);
}
