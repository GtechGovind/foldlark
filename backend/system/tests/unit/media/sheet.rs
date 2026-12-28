use std::fs;

use super::*;

/// One second of silence, as WAV.
fn sound() -> Vec<u8> {
    let data = vec![128; 8000];
    let mut file = b"RIFF".to_vec();
    file.extend((4 + 24 + 8 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(8000_u32.to_le_bytes());
    file.extend(8000_u32.to_le_bytes());
    file.extend(b"\x01\0\x08\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

#[test]
fn a_sound_says_its_length() {
    let path = std::env::temp_dir().join(format!("sheet-{}.wav", std::process::id()));
    fs::write(&path, sound()).unwrap();
    let found = read_sheet(&path, &["System.Title", "System.Media.Duration", "System.No.Such"]);
    fs::remove_file(&path).unwrap();
    let found = found.unwrap();
    assert_eq!(found, ["", "00:00:01", ""]);
}

#[test]
fn unknown_and_missing_files() {
    let path = std::env::temp_dir().join(format!("sheet-{}.zzz", std::process::id()));
    fs::write(&path, "x").unwrap();
    assert_eq!(read_sheet(&path, &["System.Title"]).unwrap(), [""]);
    fs::remove_file(&path).unwrap();
    assert_eq!(read_sheet(&path, &["System.Title"]), Err(MediaError::NotFound));
}

#[test]
fn only_parts_of_windows_and_office_run_inside_the_app() {
    let windows = env::var("SystemRoot").unwrap();
    assert!(is_safe_place(&expanded(r"%SystemRoot%\system32\propsys.dll")));
    assert!(is_safe_place(&format!(r"{windows}\System32\mf.dll")));
    assert!(!is_safe_place(&format!(r"{windows}\..\Temp\x.dll")));
    assert!(!is_safe_place(&format!("{windows}x\\x.dll")));
    assert!(!is_safe_place(r"C:\Program Files\Other\x.dll"));
    assert!(!is_safe_place("x.dll"));
}
