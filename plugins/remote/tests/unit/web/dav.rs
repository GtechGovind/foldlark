use super::*;

#[test]
fn a_list_of_items() {
    let text = "<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\"><d:response><d:href>/dav/a%20b/</d:href><d:propstat>\
        <d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>\
        <d:response><d:href>http://host:80/dav/a%20b/%C3%BC.txt</d:href><d:propstat><d:prop><d:resourcetype/>\
        <d:getcontentlength>12</d:getcontentlength><d:getlastmodified>Thu, 29 Feb 2024 12:30:15 GMT</d:getlastmodified>\
        </d:prop></d:propstat></d:response><d:response><d:href>/dav/%2e%2e</d:href></d:response>\
        <d:response><d:href>/dav/a%2fb</d:href></d:response></d:multistatus>";
    let found = read(text);
    // The last two would lead somewhere else.
    assert_eq!(found.iter().map(|(path, _)| &**path).collect::<Vec<_>>(), ["dav/a b", "dav/a b/ü.txt"]);
    assert_eq!((found[0].1.kind, found[1].1.kind), (ItemKind::Folder, ItemKind::File));
    assert_eq!((found[1].1.size, &*found[1].1.name), (12, "ü.txt"));
    assert_eq!(found[1].1.modified, Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_709_209_815)));
}
