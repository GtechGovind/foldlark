use super::super::samples::*;

#[test]
fn only_a_picture_has_facts() {
    let folder = TestFolder::new();
    let media = folder.engine().media;
    let facts = |path| media.picture_facts(path).unwrap().next_blocking();
    let found = facts(folder.file("a.bmp", &bmp(300, 150, [1, 2, 3]))).unwrap();
    assert_eq!((found.width, found.height, found.taken), (300, 150, None));
    assert!(facts(folder.file("a.txt", b"text")).is_none());
    assert!(facts(folder.file("a.jpg", b"broken")).is_none());
}
