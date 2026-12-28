use super::*;

/// A list of version 2 with files that all look the same.
fn list(names: &[&str]) -> Vec<u8> {
    let mut bytes = b"DIRC\0\0\0\x02".to_vec();
    bytes.extend((names.len() as u32).to_be_bytes());
    for name in names {
        let start = bytes.len();
        bytes.extend([0; 24]);
        bytes.extend(0o100_644_u32.to_be_bytes());
        bytes.extend([0; 12]);
        bytes.extend([7; 20]);
        bytes.extend((name.len() as u16).to_be_bytes());
        bytes.extend(name.as_bytes());
        bytes.resize(start + ((bytes.len() - start + 8) & !7), 0);
    }
    bytes.extend([0; 20]);
    bytes
}

fn parse(bytes: Vec<u8>) -> Result<Index, Problem> {
    Index::parse(bytes, Kind::Sha1, (0, 0))
}

#[test]
fn finds_what_is_below_a_folder() {
    let index = parse(list(&["a-b", "a/b", "a/c/d", "a0", "b"])).unwrap();
    assert_eq!(index.below(0..5, b"a/"), 1..3);
    assert_eq!(index.below(1..3, b"a/c/"), 2..3);
    assert_eq!(index.below(0..5, b"x/"), 5..5);
    assert_eq!(index.id(&index.entries()[4]), [7; 20]);
}

#[test]
fn a_damaged_list_is_refused_and_never_crashes() {
    assert!(parse(Vec::new()).unwrap().entries().is_empty());
    assert!(parse(list(&["b", "a"])).is_err());
    assert!(parse(list(&["a", "a"])).is_err());
    assert!(parse(list(&[""])).is_err());
    assert!(parse(b"DIRC\0\0\0\x09\0\0\0\0".to_vec()).is_err());
    // A claim of four billion files needs no memory.
    let mut many = list(&["a"]);
    many[8..12].fill(0xFF);
    assert!(parse(many).is_err());

    let whole = list(&["a", "folder/b", "folder/c"]);
    // The last bytes are a checksum, and before it only what fills up the last entry.
    for end in 1..whole.len() - 28 {
        assert!(parse(whole[..end].to_vec()).is_err(), "cut off after {end}");
    }
    for at in 0..whole.len() {
        for value in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut other = whole.clone();
            other[at] = value;
            // Whatever it says, it says it without a crash.
            let _ = parse(other);
        }
    }
}

#[test]
fn an_unknown_part_that_matters_is_refused() {
    let with = |name: &[u8; 4], part: &[u8]| {
        let mut bytes = list(&["a"]);
        bytes.truncate(bytes.len() - 20);
        bytes.extend(name);
        bytes.extend((part.len() as u32).to_be_bytes());
        bytes.extend(part);
        bytes.extend([0; 20]);
        parse(bytes)
    };
    assert!(with(b"ABCD", b"xyz").is_ok());
    assert_eq!(with(b"link", b"").err(), Some(UNKNOWN));
    let folders = with(b"TREE", &[b"\x001 1\n".as_slice(), &[1; 20], b"sub\x00-1 0\n"].concat()).unwrap();
    assert_eq!(folders.folder(b""), Some([1; 20].as_slice()));
    assert_eq!(folders.folder(b"sub"), None);
    assert!(with(b"TREE", b"\x001 1\nshort").is_err());
}
