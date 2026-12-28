use std::fs;

use backend_core::items::taken_at;

use super::*;

#[test]
fn a_file_without_a_date_has_none_and_a_missing_one_is_an_error() {
    let folder = std::env::temp_dir().join(format!("foldlark-taken-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let mut start = Vec::new();
    for (name, bytes) in [("a.jpg", &[0xff, 0xd8, 0xff, 0xda, 0, 2][..]), ("a.png", b"no picture"), ("a.zzz", b"")] {
        let path = folder.join(name);
        fs::write(&path, bytes).unwrap();
        assert_eq!(photo_taken(&path, &mut start), Ok(None), "{name}");
    }
    assert!(photo_taken(&folder.join("gone.jpg"), &mut start).is_err());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_time_on_the_clock_goes_there_and_back() {
    for taken in [taken_at(2024, 1, 15, 12, 0, 0), taken_at(2024, 7, 15, 12, 30, 1), taken_at(1999, 12, 31, 23, 59, 59)]
    {
        assert_eq!(clock_at(time_of(taken.unwrap()).unwrap()), taken);
    }
    assert_eq!(time_of(-1), None);
}
