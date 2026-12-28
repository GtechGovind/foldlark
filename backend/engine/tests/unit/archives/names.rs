use super::*;

#[test]
fn knows_archives_by_their_name() {
    for name in ["a.zip", "A.7Z", "a.tar.gz", "a.zip.001", "a.tar.zst.001", "x.part1.rar", ".zip.zip"] {
        assert!(is_archive(Path::new(name)), "{name}");
    }
    for name in ["a.docx", "zip", "a.001", "a.zip.002", "a.zipx", ""] {
        assert!(!is_archive(Path::new(name)), "{name}");
    }
    assert!(may_be_inside(Path::new(r"C:\x\a.zip\b\c.txt")));
    assert!(!may_be_inside(Path::new(r"C:\x\b\c.txt")));
    assert!(!may_be_inside(Path::new(r"\\.\@Office\a.zip\b")), "a server has its own folders");
}

#[test]
fn the_folder_gets_the_name_without_endings() {
    let cases = [
        ("photos.zip", "photos"),
        ("a.b.tar.gz", "a.b"),
        ("a.tgz", "a"),
        ("a.7z.001", "a"),
        ("a.tar.zst.001", "a"),
        ("film.part01.rar", "film"),
        ("part1.rar", "part1"),
        ("end. .zip", "end"),
        (".zip", ".zip"),
    ];
    for (name, expected) in cases {
        assert_eq!(stem(&Path::new(r"C:\x").join(name)), expected, "{name}");
    }
}

#[test]
fn finds_archives_in_archives() {
    assert_eq!(next_archive("a/b.zip/c.txt", false), Some(7));
    assert_eq!(next_archive("a/b.zip", false), None);
    assert_eq!(next_archive("a/b.zip", true), Some(7));
    assert_eq!(next_archive("", true), None);
}

#[test]
fn a_bad_name_never_replaces_the_path() {
    assert_eq!(join(Path::new(r"C:\a.zip"), "C:/evil.exe"), Path::new(r"C:\a.zip\C:\evil.exe"));
    assert_eq!(join(Path::new(r"C:\a.zip"), ""), Path::new(r"C:\a.zip"));
    assert_eq!(known_code("archive_link"), "archive_link");
    assert_eq!(known_code("anything else"), "failed");
}
