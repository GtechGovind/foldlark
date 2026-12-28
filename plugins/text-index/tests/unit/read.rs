use super::*;
use std::fs;

struct TestFile(std::path::PathBuf);

impl TestFile {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("text-index-read-{name}-{}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        Self(path)
    }

    fn read(&self) -> Result<String, Skipped> {
        let mut all = Vec::new();
        read_text(&self.0, &mut Buffers::default(), &mut |lines| {
            all.extend_from_slice(lines);
            false
        })?;
        Ok(String::from_utf8(all).unwrap())
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn every_encoding_becomes_the_same_text() {
    let text = "größe €\r\nline 2";
    let units =
        |swap: fn(u16) -> [u8; 2]| "\u{FEFF}größe €\r\nline 2".encode_utf16().flat_map(swap).collect::<Vec<_>>();
    let old = b"gr\xF6\xDFe \x80\r\nline 2";
    for (name, bytes) in
        [("utf8", text.as_bytes()), ("le", &units(u16::to_le_bytes)), ("be", &units(u16::to_be_bytes)), ("old", old)]
    {
        assert_eq!(TestFile::new(name, bytes).read().unwrap(), text, "{name}");
    }
    assert_eq!(TestFile::new("empty", b"").read().unwrap(), "");
}

#[test]
fn a_file_of_many_blocks_is_read_completely() {
    let mut text = String::new();
    for number in 0..200_000 {
        text += &format!("line é {number}\n");
    }
    text += &"no line end".repeat(500_000);
    assert!(TestFile::new("blocks", text.as_bytes()).read().unwrap() == text);
}

#[test]
fn what_is_no_text_or_too_large_is_passed_over_after_a_quick_look() {
    let data: Vec<u8> = (0..200_000_u32).map(|number| (number.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    assert_eq!(TestFile::new("data", &data).read(), Err(Skipped::NotText));
    let large = TestFile::new("large", b"text");
    // Without writing anything: the file only says that it is long.
    fs::File::options().write(true).open(&large.0).unwrap().set_len(LARGEST + 1).unwrap();
    assert_eq!(large.read(), Err(Skipped::TooLarge));
    let gone = read_text(Path::new("C:/no/such/file"), &mut Buffers::default(), &mut |_| false);
    assert_eq!(gone, Err(Skipped::Closed));
}
