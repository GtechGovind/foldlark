use super::*;

fn long(path: &str) -> Option<String> {
    long_path(Path::new(path)).ok().map(|path| path.to_str().unwrap().to_owned())
}

#[test]
fn full_paths_get_the_long_form() {
    for (path, expected) in [
        (r"C:\", r"\\?\C:\"),
        ("C:/a/b/", r"\\?\C:\a\b"),
        (r"C:\a\.\b\..\c", r"\\?\C:\a\c"),
        (r"C:\..\..\a", r"\\?\C:\a"),
        (r"C:\dots...\CON", r"\\?\C:\dots...\CON"),
        (r"C:\space ", r"\\?\C:\space "),
        (r"\\server\share", r"\\?\UNC\server\share\"),
        (r"\\server\share\a", r"\\?\UNC\server\share\a"),
        (r"\\?\C:\a.", r"\\?\C:\a."),
    ] {
        assert_eq!(long(path).as_deref(), Some(expected), "{path}");
    }
}

#[test]
fn unclear_paths_are_refused() {
    for path in ["", "a", r"\a", "C:", "C:a", r"\\.\COM1", "C:\\a\0b", r"C:\a\D:\b"] {
        assert_eq!(long(path), None, "{path:?}");
    }
}
