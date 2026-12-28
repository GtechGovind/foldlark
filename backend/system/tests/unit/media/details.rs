use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
};

use windows::Win32::{Graphics::Imaging::GUID_ContainerFormatJpeg, Storage::FileSystem::FILE_SHARE_READ};

use super::{super::samples::*, *};

fn photo(folder: &TestFolder, name: &str) -> PathBuf {
    let path = folder.path(name);
    encode(&path, GUID_ContainerFormatJpeg, &quarters(64, 32), 1, 0).unwrap();
    path
}

fn value(path: &Path, name: &str) -> Option<String> {
    read_details(path, &[name]).unwrap().remove(0).value
}

#[test]
fn details_of_a_photo_change_and_the_picture_stays() {
    let folder = TestFolder::new();
    let path = photo(&folder, "a photo.jpg");
    let made = path.metadata().unwrap().created().unwrap();
    let new = [
        ("System.Title", Some("Über den Wolken")),
        ("System.Keywords", Some("sky;  blue ; ")),
        ("System.Rating", Some("75")),
        ("System.Photo.DateTaken", None),
    ];
    write_details(&path, &new).unwrap();
    assert_eq!(value(&path, "System.Title").as_deref(), Some("Über den Wolken"));
    assert_eq!(value(&path, "System.Keywords").as_deref(), Some("sky; blue"));
    assert_eq!(value(&path, "System.Rating").as_deref(), Some("75"));
    assert_eq!(seen(&super::super::load_picture(&path, 64, &|| false).unwrap()), "rgbw");
    assert_eq!(path.metadata().unwrap().created().unwrap(), made);
    write_details(&path, &[("System.Title", None)]).unwrap();
    assert_eq!(value(&path, "System.Title"), None);
    assert_eq!(value(&path, "System.Rating").as_deref(), Some("75"));
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "nothing is left behind");
}

#[test]
fn a_file_that_is_open_elsewhere_stays_as_it_is() {
    let folder = TestFolder::new();
    let path = photo(&folder, "open.jpg");
    let before = fs::read(&path).unwrap();
    // As an editor holds it: others may read, nobody may write or delete.
    let held = OpenOptions::new().read(true).write(true).share_mode(FILE_SHARE_READ.0).open(&path).unwrap();
    assert_eq!(write_details(&path, &[("System.Title", Some("new"))]), Err(OperationError::InUse));
    drop(held);
    // A reader that lets nobody delete it is only noticed at the last step.
    let held = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&path).unwrap();
    assert_eq!(write_details(&path, &[("System.Title", Some("new"))]), Err(OperationError::InUse));
    drop(held);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    write_details(&path, &[("System.Title", Some("new"))]).unwrap();
}

#[test]
fn a_kind_of_file_without_details_stays_as_it_is() {
    let folder = TestFolder::new();
    for name in ["notes.txt", "broken.jpg", "no ending"] {
        let path = folder.path(name);
        fs::write(&path, "not a photo").unwrap();
        assert!(write_details(&path, &[("System.Title", Some("new"))]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not a photo");
        assert!(read_details(&path, &["System.Title"]).unwrap_or_default().iter().all(|it| it.value.is_none()));
    }
    assert_eq!(fs::read_dir(folder.path("")).unwrap().count(), 3);
}

#[test]
fn read_only_files_and_second_names_are_refused() {
    let folder = TestFolder::new();
    let path = photo(&folder, "one.jpg");
    fs::hard_link(&path, folder.path("two.jpg")).unwrap();
    let title = [("System.Title", Some("new"))];
    assert_eq!(write_details(&path, &title), Err(OperationError::SeveralNames));
    fs::remove_file(folder.path("two.jpg")).unwrap();
    let mut rights = path.metadata().unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&path, rights.clone()).unwrap();
    assert_eq!(write_details(&path, &title), Err(OperationError::ReadOnly));
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&path, rights).unwrap();
}

#[test]
fn hidden_streams_stay_with_the_file() {
    let folder = TestFolder::new();
    let path = photo(&folder, "stream.jpg");
    let stream = PathBuf::from(format!("{}:note", path.display()));
    fs::File::create(&stream).unwrap().write_all(b"mine").unwrap();
    write_details(&path, &[("System.Title", Some("new"))]).unwrap();
    assert_eq!(fs::read(&stream).unwrap(), b"mine");
}

#[test]
fn only_parts_of_windows_and_office_are_let_in() {
    let windows = env::var("SystemRoot").unwrap();
    let programs = env::var("ProgramFiles").unwrap();
    assert!(is_safe_place(Path::new(&format!(r"{windows}\system32\propsys.dll"))));
    assert!(is_safe_place(Path::new(&format!(r"{programs}\Microsoft Office\root\Microsoft Shared\Office16\x.dll"))));
    assert!(!is_safe_place(Path::new(&format!(r"{programs}\Other\x.dll"))));
    assert!(!is_safe_place(Path::new(&format!(r"{windows}\..\Users\x.dll"))));
    assert!(!is_safe_place(Path::new(r"C:\Users\me\Microsoft Shared\x.dll")));
    assert!(!is_safe_place(Path::new("x.dll")));
}
#[test]
fn a_song_gets_artists_a_year_and_stars() {
    let folder = TestFolder::new();
    let song = folder.path("song.mp3");
    // Silence: a frame of 417 bytes, many times.
    let frame: Vec<u8> = [0xFF, 0xFB, 0x90, 0x64].into_iter().chain([0; 413]).collect();
    fs::write(&song, frame.repeat(200)).unwrap();
    let new = [
        ("System.Title", Some("Song")),
        ("System.Music.Artist", Some("One; Two")),
        ("System.Music.TrackNumber", Some("3")),
        ("System.Media.Year", Some("1999")),
        ("System.Rating", Some("80")),
    ];
    write_details(&song, &new).unwrap();
    for (name, wanted) in new {
        assert_eq!(value(&song, name).as_deref(), wanted, "{name}");
    }
    let after = fs::read(&song).unwrap();
    // Text in place of a number is not written, and neither is anything else with it.
    assert!(write_details(&song, &[("System.Title", Some("No")), ("System.Media.Year", Some("soon"))]).is_err());
    assert_eq!(fs::read(&song).unwrap(), after);
}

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
    let folder = TestFolder::new();
    let path = folder.path("silence.wav");
    fs::write(&path, sound()).unwrap();
    let found = read_details(&path, &["System.Title", "System.Media.Duration", "System.No.Such"]).unwrap();
    let shown: Vec<_> = found.iter().map(|detail| (&*detail.name, &*detail.shown)).collect();
    assert_eq!(shown, [("System.Title", ""), ("System.Media.Duration", "00:00:01")]);
}
