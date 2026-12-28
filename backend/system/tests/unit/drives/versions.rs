use super::*;
use crate::folders::test_folder::TestFolder;
use std::time::{Duration, UNIX_EPOCH};

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

#[test]
fn the_answer_of_a_share_is_read() {
    let names = "@GMT-2026.12.01-10.00.00\0@GMT-2026.11.30-09.08.07\0\0";
    let mut answer = vec![2, 0, 0, 0, 2, 0, 0, 0, 104, 0, 0, 0];
    answer.extend(names.encode_utf16().flat_map(u16::to_le_bytes));
    answer.extend([0; 50]);
    assert_eq!(read_names(&answer), ["@GMT-2026.12.01-10.00.00", "@GMT-2026.11.30-09.08.07"]);
    assert!(read_names(&[0; 12]).is_empty() && read_names(&[]).is_empty());
    assert_eq!(time_of("@GMT-1970.01.02-00.00.01"), Some(at(86_401)));
    for bad in ["@GMT-2026.13.01-10.00.00", "@GMT-2026.02.30-10.00.00", "@GMT-2026.12-10.00.00", "a", "@GMT-"] {
        assert_eq!(time_of(bad), None, "{bad}");
    }
}

#[test]
fn the_place_in_an_older_state_is_right() {
    let share = share_of(Path::new(r"C:\Users\me\a.txt")).unwrap();
    assert_eq!(share, Path::new(r"\\localhost\C$\"));
    let old = share_with(&share, "@GMT-2026.12.01-10.00.00", Path::new(r"C:\Users\me\a.txt"));
    assert_eq!(old.unwrap(), Path::new(r"\\localhost\C$\@GMT-2026.12.01-10.00.00\Users\me\a.txt"));
    assert_eq!(share_with(&share, "@GMT", Path::new(r"C:\a\..\b")), None);
    assert_eq!(share_of(Path::new(r"\\server\share\a")).unwrap(), Path::new(r"\\server\share\"));
    assert_eq!(share_of(Path::new("a")), None);
}

#[test]
fn the_same_old_file_is_listed_once() {
    let version = |kept, modified, size| Version {
        path: PathBuf::from(format!("{kept}")),
        kept: at(kept),
        modified: Some(at(modified)),
        is_folder: false,
        size,
    };
    let all = different(vec![version(10, 1, 5), version(30, 2, 5), version(20, 1, 5), version(40, 2, 6)]);
    let kept: Vec<_> = all.iter().map(|version| version.kept).collect();
    assert_eq!(kept, [at(40), at(30), at(20)]);
}

#[test]
fn copies_of_file_history_are_found() {
    let folder = TestFolder::new();
    let settings = "<DataProtectionUserConfig><UserName>me</UserName><PCName>PC</PCName><Target>\
        <TargetUrl>E:\\A &amp; B\\</TargetUrl></Target></DataProtectionUserConfig>";
    assert_eq!(history_place(settings).unwrap(), Path::new(r"E:\A & B\FileHistory\me\PC\Data"));
    assert_eq!(history_place("<UserName>me</UserName>"), None);
    let kept = folder.0.join(r"C\Users\me");
    fs::create_dir_all(&kept).unwrap();
    for name in [
        "letter (2026_12_01 10_00_00 UTC).txt",
        "letter (2026_12_02 10_00_00 UTC).txt",
        "letter (2).txt",
        "letter (2026_12_01 10_00_00 UTC).doc",
        "letters (2026_12_01 10_00_00 UTC).txt",
        "letter (2026_99_01 10_00_00 UTC).txt",
    ] {
        fs::write(kept.join(name), name).unwrap();
    }
    let found = in_history(&folder.0, Path::new(r"C:\Users\me\Letter.txt"));
    assert!(found.is_empty(), "another name");
    let mut found = in_history(&folder.0, Path::new(r"C:\Users\me\letter.txt"));
    found.sort_by_key(|version| version.kept);
    assert_eq!(found.len(), 2);
    assert!(found[1].kept > found[0].kept && found[0].size > 0);
}

#[test]
fn asking_this_pc_works_without_older_copies_too() {
    let folder = TestFolder::new();
    // A new file cannot have any.
    assert_eq!(versions(&folder.file("new.txt"), &|| false).unwrap(), []);
    assert_eq!(versions(Path::new("no drive"), &|| false).unwrap(), []);
}
