use super::*;

#[test]
fn paths_get_the_long_form() {
    let long = |path: &str| long_path(Path::new(path)).into_os_string().into_string().unwrap();
    assert_eq!(long(r"C:\"), r"\\?\C:\");
    assert_eq!(long("C:/a/b. "), r"\\?\C:\a\b. ");
    assert_eq!(long(r"\\server\share\a"), r"\\?\UNC\server\share\a");
    assert_eq!(long(r"\\?\C:\a"), r"\\?\C:\a");
}
