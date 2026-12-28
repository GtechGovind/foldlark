use super::*;

#[test]
fn the_name_of_a_part_says_where_it_comes_from_and_where_it_goes() {
    let look = Look { size: 5, modified: Some(UNIX_EPOCH) };
    let (from, to) = (Path::new(r"C:\a\x.bin"), Path::new(r"D:\b\X.bin"));
    let name = |from: &Path, look, to: &Path| partial_path(from, look, to).file_name().unwrap().to_owned();
    let first = name(from, look, to);
    assert!(is_partial(first.to_str().unwrap()), "{first:?}");
    assert_eq!(partial_path(from, look, to).parent(), to.parent());
    assert_eq!(first, name(from, look, Path::new(r"D:\b\x.BIN")));
    assert_ne!(first, name(Path::new(r"C:\c\x.bin"), look, to));
    assert_ne!(first, name(from, Look { size: 6, ..look }, to));
    assert_ne!(first, name(from, Look { modified: None, size: 5 }, Path::new(r"D:\b\y.bin")));
    for other in ["~12-0.tmp", "photo.part", "~0123456789abcdeX.part", "~.part"] {
        assert!(!is_partial(other), "{other}");
    }
}
