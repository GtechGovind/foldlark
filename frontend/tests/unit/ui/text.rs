use super::*;

#[test]
fn numbers_and_sizes_read_well() {
    assert_eq!([0, 999, 1000, 1234567].map(number), ["0", "999", "1,000", "1,234,567"]);
    let sizes = [0, 1023, 1024, 1536, 102_400, 1_048_064, 1_500_000_000, u64::MAX].map(size);
    assert_eq!(sizes, ["0 bytes", "1023 bytes", "1.0 KB", "1.5 KB", "100 KB", "1.0 MB", "1.4 GB", "16384 PB"]);
}

#[test]
fn shortcuts_read_well() {
    let back = Shortcut { ctrl: false, alt: true, shift: false, key: "left" };
    assert_eq!(shortcut(&back), "Alt Left");
    assert_eq!(shortcut(&Shortcut { ctrl: true, alt: false, shift: true, key: "p" }), "Ctrl Shift P");
}

#[test]
fn every_language_file_can_be_read_and_no_key_is_there_twice() {
    let mut keys = std::collections::HashSet::new();
    for file in ENGLISH {
        for key in serde_json::from_str::<HashMap<String, String>>(file).unwrap().into_keys() {
            assert!(keys.insert(key.clone()), "{key} is there twice");
        }
    }
}
