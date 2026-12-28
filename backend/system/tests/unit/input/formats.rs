use super::*;

#[test]
fn a_file_list_has_the_bytes_windows_documents() {
    let bytes = file_list(&[PathBuf::from(r"C:\a")]).unwrap();
    assert_eq!(bytes[..20], [20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(bytes[20..], [b'C', 0, b':', 0, b'\\', 0, b'a', 0, 0, 0, 0, 0]);
    assert_eq!(size_of::<DROPFILES>(), 20);
}

#[test]
fn windows_reads_our_list_and_we_read_it_back() {
    // The last name has half a letter pair, which is not valid text but is a valid file name.
    let odd = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x61]);
    let mut files = vec![PathBuf::from(r"C:\one two.txt"), r"\\server\share\ü 日本.txt".into(), odd.into()];
    files.push(format!(r"C:\{}\{}", "long".repeat(50), "path".repeat(50)).into());
    let memory = shared_memory(&file_list(&files).unwrap()).unwrap();
    assert_eq!(read_file_list(*memory), files);
    assert!(read_file_list(*shared_memory(&file_list(&[]).unwrap()).unwrap()).is_empty());
}

#[test]
fn other_apps_get_paths_without_our_prefix_and_never_another_file() {
    let bytes = |path: &str| file_list(&[PathBuf::from(path)]);
    assert_eq!(bytes(r"\\?\C:\a").unwrap(), bytes(r"C:\a").unwrap());
    assert_eq!(bytes(r"\\?\UNC\server\share\a").unwrap(), bytes(r"\\server\share\a").unwrap());
    // Other apps would drop the dot, and take the file `odd` instead.
    assert!(bytes(r"C:\a\odd.").is_err());
}

#[test]
fn cut_and_copy_are_told_apart() {
    for cut in [true, false] {
        let effect = read_effect(*shared_memory(&wanted_effect(cut)).unwrap());
        assert_eq!(is_cut(effect), cut);
    }
    // What File Explorer writes for a copy and for a cut, and an app that writes nothing.
    assert!(!is_cut(Some(DROPEFFECT(5))));
    assert!(is_cut(Some(DROPEFFECT(2))));
    assert!(!is_cut(Some(DROPEFFECT(3))));
    assert!(!is_cut(None));
    assert_eq!(read_effect(*shared_memory(&[2, 0]).unwrap()).filter(|effect| effect.0 > 3), None);
}

#[test]
fn a_text_is_read_up_to_its_end_and_never_past_its_memory() {
    let bytes = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let read = |text: &str, most| read_text(*shared_memory(&bytes(text)).unwrap(), most);
    assert_eq!(read("C:\\a\0rest", 100).as_deref(), Some("C:\\a"));
    assert_eq!(read("a long secret text without an end\0", 5), None);
    // Windows may round the size up, but there is always an end.
    assert!(read("abcd", 100).is_some_and(|text| text.starts_with("abcd") && text.len() < 40));
}
