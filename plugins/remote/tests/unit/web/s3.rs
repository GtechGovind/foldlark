use super::{listing::Page, *};

#[test]
fn folders_are_parts_of_names() {
    let text = "<ListBucketResult><Prefix>a/</Prefix><Contents><Key>a/</Key><Size>0</Size></Contents>\
        <Contents><Key>a/b+c%2B.txt</Key><LastModified>2024-02-29T12:30:15.000Z</LastModified><Size>5</Size></Contents>\
        <Contents><Key>a/..</Key></Contents><CommonPrefixes><Prefix>a/d/</Prefix></CommonPrefixes>\
        <CommonPrefixes><Prefix>a//</Prefix></CommonPrefixes>\
        <NextContinuationToken>x=</NextContinuationToken></ListBucketResult>";
    let page = Page::read(text);
    assert_eq!(page.next.as_deref(), Some("x="));
    let entries = page.entries("a/");
    assert_eq!(entries.iter().map(|entry| &*entry.name).collect::<Vec<_>>(), ["d", "b c+.txt"]);
    assert_eq!((entries[0].kind, entries[1].size), (ItemKind::Folder, 5));
}

#[test]
fn places_in_buckets() {
    assert_eq!(Place::new("").unwrap(), None);
    let place = Place::inside("bucket/a b/c").unwrap();
    assert_eq!(place.address(), "/bucket/a%20b/c");
    assert_eq!(place.as_folder().key, "a b/c/");
    assert_eq!(Place::inside("bucket"), Err("only_in_buckets"));
    assert_eq!(Place::new("bucket").unwrap().unwrap().as_folder().key, "");
    assert_eq!(meaning("<Error><Code>NoSuchKey</Code></Error>"), Some(NOT_FOUND));
    assert_eq!(meaning("<html>"), None);
}
