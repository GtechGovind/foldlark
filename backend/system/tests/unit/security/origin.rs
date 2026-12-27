use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn the_website_is_read_from_the_note_of_the_browser() {
    let folder = TestFolder::new();
    let file = folder.file("a.zip");
    assert_eq!(origin(&file), None);
    let mut note = file.clone().into_os_string();
    note.push(":Zone.Identifier");
    let text = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.Example.com/page?x=1\r\nHostUrl=https://cdn.test/a.zip\r\n";
    std::fs::write(&note, text).unwrap();
    assert_eq!(origin(&file).as_deref(), Some("example.com"));
}

#[test]
fn only_a_real_website_counts() {
    assert_eq!(site("HostUrl=about:internet"), None);
    assert_eq!(site("ZoneId=3"), None);
    assert_eq!(
        site("ReferrerUrl=C:\\old.zip\nHostUrl=http://user:secret@files.test:8080/a").as_deref(),
        Some("files.test")
    );
}
