use super::*;

#[test]
fn each_part_opens_its_folder() {
    for (path, names) in [
        (r"C:\one\two", vec!["C:", "one", "two"]),
        (r"C:\", vec!["C:"]),
        (r"\\?\C:\one", vec!["C:", "one"]),
        (r"\\server", vec![r"\\server"]),
        (r"\\server\share\one", vec![r"\\server\share", "one"]),
        (r"\\?\UNC\server\share\one", vec![r"\\server\share", "one"]),
        (r"\\wsl.localhost\Ubuntu\home", vec!["Ubuntu", "home"]),
        (r"\\.\@My office\one", vec!["My office", "one"]),
        (r"\\.\@My office\", vec!["My office"]),
    ] {
        let parts = address_parts(Path::new(path));
        assert_eq!(parts.iter().map(|part| part.name.as_str()).collect::<Vec<_>>(), names);
        assert_eq!(parts.last().unwrap().folder, Path::new(path));
        assert!(parts.windows(2).all(|pair| pair[1].folder.parent() == Some(&pair[0].folder)));
    }
}

#[test]
fn pasted_paths_are_cleaned() {
    for (text, path) in [
        (r#" "C:\My Files\a" "#, r"C:\My Files\a"),
        ("\u{202A}C:\\a\r\n", r"C:\a"),
        (r#"" C:\a ""#, r"C:\a"),
        ("C:/a//b/", r"C:\a\b"),
        (r"C:\a\.\..\b", r"C:\b"),
        (r"C:\..\..", r"C:\"),
        ("c:", r"c:\"),
        (r"\\server\share\a", r"\\server\share\a"),
        (r"\\server\", r"\\server"),
        ("//server", r"\\server"),
        (r"\\?\C:\odd. ", r"\\?\C:\odd."),
        (r"C:\it's", r"C:\it's"),
        (r"\\.\@My office\a\..\b", r"\\.\@My office\b"),
    ] {
        assert_eq!(typed_path(text).unwrap().as_os_str(), path, "{text}");
    }
    for text in ["", "  ", "\"\"", "docs", r"C:docs", r"\docs", ".."] {
        assert_eq!(typed_path(text), None, "{text}");
    }
}

#[test]
fn a_deleted_folder_leads_to_the_nearest_one() {
    let exists = |folder: &Path| folder == Path::new(r"C:\a") || folder == Path::new(r"C:\");
    assert_eq!(nearest_folder(Path::new(r"C:\a\b\c"), exists), Some(r"C:\a".into()));
    assert_eq!(nearest_folder(Path::new(r"D:\a"), exists), None);
}
