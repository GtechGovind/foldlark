use super::*;
use crate::folders::test_folder::TestFolder;

const MARK: &str =
    "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.com/page\r\nHostUrl=https://example.com/a.zip?x=1\r\n";

#[test]
fn a_download_says_where_it_came_from_and_can_be_unblocked() {
    let folder = TestFolder::new();
    let file = folder.file("a.zip");
    assert_eq!(origin(&file).unwrap(), None);
    set_mark(&file, Some(MARK)).unwrap();
    let changed = file.metadata().unwrap().modified().unwrap();
    let found = origin(&file).unwrap().unwrap();
    assert!(found.is_blocked);
    assert_eq!(found.from.as_deref(), Some("https://example.com/a.zip?x=1"));
    assert_eq!(found.page.as_deref(), Some("https://example.com/page"));
    set_mark(&file, None).unwrap();
    assert_eq!(origin(&file).unwrap(), None);
    set_mark(&file, None).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "test");
    assert_eq!(file.metadata().unwrap().modified().unwrap(), changed);
}

#[test]
fn odd_marks_are_no_problem() {
    assert_eq!(read_mark(""), Origin::default());
    assert_eq!(read_mark("ZoneId=\u{fffd}\nHostUrl="), Origin::default());
    assert!(!read_mark("ZoneId=0").is_blocked);
    assert!(read_mark(" zoneid = 4 ").is_blocked);
    let folder = TestFolder::new();
    let file = folder.file("long");
    set_mark(&file, Some(&"x".repeat(MOST as usize + 10))).unwrap();
    assert_eq!(mark(&file).unwrap().unwrap().len(), MOST as usize);
    assert!(origin(&folder.0.join("gone")).unwrap().is_none());
}

#[test]
fn the_website_comes_from_the_page_and_only_a_real_one_counts() {
    let site = |mark| read_mark(mark).site();
    assert_eq!(read_mark(MARK).site().as_deref(), Some("example.com"));
    let both = "ReferrerUrl=https://www.Example.com/page?x=1\r\nHostUrl=https://cdn.test/a.zip\r\n";
    assert_eq!(site(both).as_deref(), Some("example.com"));
    assert_eq!(site("HostUrl=about:internet"), None);
    assert_eq!(site("ZoneId=3"), None);
    let old = "ReferrerUrl=C:\\old.zip\nHostUrl=http://user:secret@files.test:8080/a";
    assert_eq!(site(old).as_deref(), Some("files.test"));
}
