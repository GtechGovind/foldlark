use super::*;

#[test]
fn a_remote_path_is_a_path_like_any_other() {
    let path = remote_path("My office", "a/b c/d.txt");
    assert_eq!(path, Path::new(r"\\.\@My office\a\b c\d.txt"));
    assert!(path.is_absolute() && is_remote(&path));
    assert_eq!(split_remote(&path), Some(("My office".into(), "a/b c/d.txt".into())));
    let root = path.ancestors().last().unwrap();
    assert_eq!(split_remote(root), Some(("My office".into(), String::new())));
    assert_eq!(root.join("a"), remote_path("My office", "a"));
    assert_eq!(root, remote_path("My office", ""));
    assert_eq!(split_remote(&path.join("..")).unwrap().1, "a/b c");
    assert_eq!(split_remote(&root.join("..")), None);
    for other in [r"C:\a", r"\\server\share\a", r"\\.\C:\a", r"\\?\C:\a", "a"] {
        assert!(split_remote(Path::new(other)).is_none() && !is_remote(Path::new(other)), "{other}");
    }
}

#[test]
fn every_name_comes_back() {
    let names: [&[u8]; 8] =
        [b"plain.txt", "\u{fc}n\u{ef}".as_bytes(), b"a:b?*", b"back\\slash", b"dot.", b"space ", b"\xff\xfe", b"\x01"];
    for bytes in names {
        let name = to_name(bytes);
        assert_eq!(from_name(&name), bytes, "{name:?}");
        assert!(!name.contains([':', '\\', '?', '*', '/']) && !name.ends_with(['.', ' ']));
    }
    assert_eq!(to_name(b"plain.txt"), "plain.txt");
    assert!(is_server_name("My office"));
    for name in ["", " a", "a/b", "a\\b", "c:", "a."] {
        assert!(!is_server_name(name), "{name:?}");
    }
}
