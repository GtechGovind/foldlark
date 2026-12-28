use super::*;

#[test]
fn numbers_and_sizes_read_well() {
    assert_eq!([0, 999, 1000, 1234567].map(number), ["0", "999", "1,000", "1,234,567"]);
    let sizes = [0, 1, 1023, 1024, 1536, 102_400, 1_048_064, 1_500_000_000, u64::MAX].map(size);
    assert_eq!(
        sizes,
        ["0 bytes", "1 byte", "1023 bytes", "1.0 KB", "1.5 KB", "100 KB", "1.0 MB", "1.4 GB", "16384 PB"]
    );
}

#[test]
fn a_name_with_a_gap_in_it_keeps_its_place() {
    assert_eq!(t_with_both("tools.sync.one_way", "a{}", "b"), "a{} to b");
}

#[test]
fn shortcuts_read_well() {
    let read = |keys| shortcut(&Keys::parse(keys).unwrap());
    assert_eq!(read("alt+left"), "Alt Left");
    assert_eq!(read("ctrl+shift+p"), "Ctrl Shift P");
    assert_eq!(read("ctrl+k ctrl+s"), "Ctrl K, Ctrl S");
}

#[test]
fn a_long_path_may_break_after_each_folder() {
    let shown = path_in_lines(Path::new(r"C:\Users\Ada Long\Notes"));
    assert_eq!(shown.split('\u{200b}').collect::<Vec<_>>(), [r"C:\", r"Users\", r"Ada Long\", "Notes"]);
}
