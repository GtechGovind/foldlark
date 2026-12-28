use std::{path::PathBuf, time::Duration};

use windows::{
    Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    },
    core::PWSTR,
};

use super::{
    super::{
        Care, Signals, Work, run_with,
        tests::{Temp, done, to},
    },
    *,
};

const EXACT: Care = Care { verify: false, exact: true, quiet: false };

fn rights_of(path: &Path) -> String {
    let path = HSTRING::from(path);
    let mut size = 0;
    let mut room = vec![0_u64; 1024];
    let rights = PSECURITY_DESCRIPTOR(room.as_mut_ptr().cast());
    let mut text = PWSTR::null();
    // SAFETY: the room is larger than any descriptor of these tests. The small text is never freed.
    unsafe {
        GetFileSecurityW(&path, DACL_SECURITY_INFORMATION.0, Some(rights), 8192, &raw mut size).ok().unwrap();
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            rights,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &raw mut text,
            None,
        )
        .unwrap();
        text.to_string().unwrap()
    }
}

fn give_rights(path: &Path, text: &str) {
    let mut rights = PSECURITY_DESCRIPTOR::default();
    // SAFETY: both texts live until the calls return. The small descriptor is never freed.
    unsafe {
        let text = HSTRING::from(text);
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&text, SDDL_REVISION_1, &raw mut rights, None).unwrap();
        SetFileSecurityW(&HSTRING::from(path), DACL_SECURITY_INFORMATION, rights).ok().unwrap();
    }
}

fn age(path: &Path, days: u64) {
    let date = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000 + days * 86_400);
    let times = fs::FileTimes::new().set_modified(date).set_accessed(date);
    let times = std::os::windows::fs::FileTimesExt::set_created(times, date - Duration::from_secs(9999));
    let file = File::options().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(path).unwrap();
    file.set_times(times).unwrap();
}

/// Everything that must stay: dates, attributes and permissions.
fn facts(path: &Path) -> (u64, u64, u32, String) {
    let data = fs::metadata(path).unwrap();
    (data.creation_time(), data.last_write_time(), data.file_attributes(), rights_of(path))
}

fn copy(from: &Path, copy: &Path) {
    let signals = Signals { stopped: &|| false, paused: &|| false };
    let copied = run_with(Work::Copy(&[to(from, copy, false)]), EXACT, signals, &mut |_| {}).unwrap();
    assert_eq!((copied.outcomes, copied.inside), (vec![done(copy)], Vec::new()));
}

#[test]
fn dates_streams_and_permissions_stay_for_files_and_folders() {
    let temp = Temp::new();
    let files =
        [temp.file("from/a.txt", "a"), temp.file("from/deep/own.txt", "own"), temp.file("from/deep/ro.txt", "r")];
    fs::write(temp.path("from/a.txt:mark"), "stream").unwrap();
    // One that takes nothing from its folder, and only lets everyone read besides its owner.
    give_rights(&files[1], "D:P(A;;FA;;;OW)(A;;FA;;;BA)(A;;FR;;;WD)");
    let mut rights = fs::metadata(&files[2]).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&files[2], rights).unwrap();
    let folders = [temp.path("from/deep"), temp.path("from")];
    for (days, path) in files[..2].iter().chain(&folders).enumerate() {
        age(path, days as u64);
    }
    let all: Vec<PathBuf> = files.iter().chain(&folders).cloned().collect();
    let before: Vec<_> = all.iter().map(|path| facts(path)).collect();

    copy(&temp.path("from"), &temp.path("copy"));
    for (path, before) in all.iter().zip(&before) {
        let copied = temp.path("copy").join(path.strip_prefix(temp.path("from")).unwrap());
        assert_eq!(&facts(&copied), before, "{path:?}");
        assert_eq!(&facts(path), before, "the original of {path:?}");
    }
    assert_eq!(fs::read_to_string(temp.path("copy/a.txt:mark")).unwrap(), "stream");
    for path in [temp.path("from/deep/ro.txt"), temp.path("copy/deep/ro.txt")] {
        super::super::between::remove(&path).unwrap();
    }
}

#[test]
fn a_file_with_gaps_takes_no_more_room_than_before() {
    let temp = Temp::new();
    let from = temp.path("disk.img");
    let file = File::options().read(true).write(true).create_new(true).open(&from).unwrap();
    // SAFETY: the file is open for writing, and there is nothing to give or get.
    unsafe { DeviceIoControl(HANDLE(file.as_raw_handle()), FSCTL_SET_SPARSE, None, 0, None, 0, None, None) }.unwrap();
    let size = 3 << 30;
    file.set_len(size).unwrap();
    // More parts than are asked for at a time, and none at the end.
    let places: Vec<u64> = (0..100).map(|number| (number * 17) << 20).collect();
    for place in &places {
        file.seek_write(b"content", *place).unwrap();
    }
    drop(file);

    copy(&from, &temp.path("copy.img"));
    let file = File::open(temp.path("copy.img")).unwrap();
    assert_eq!(file.metadata().unwrap().len(), size);
    let (parts, more) = parts_with_content(&file, 0, size).unwrap();
    assert!(more && parts.iter().map(|(start, end)| end - start).sum::<u64>() < 64 << 20, "{parts:?}");
    for place in places {
        let mut read = [0; 9];
        file.seek_read(&mut read, place).unwrap();
        assert_eq!(&read, b"content\0\0");
    }
    // Without the option Windows decides, and the content is the same.
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
}
