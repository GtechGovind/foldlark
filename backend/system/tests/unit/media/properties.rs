use std::{fs, sync::Mutex};

use windows::Win32::Graphics::Imaging::GUID_ContainerFormatJpeg;

use super::{super::samples::*, *};

#[test]
fn windows_names_its_columns() {
    let all = all_properties().unwrap();
    assert!(all.len() > 100, "{}", all.len());
    for name in ["System.Music.Artist", "System.DateCreated", "System.Image.Dimensions"] {
        assert!(all.iter().any(|property| property.name == name), "{name}");
    }
    assert!(all.iter().all(|property| !property.label.is_empty()));
}

#[test]
fn each_file_gets_its_texts_or_empty_ones() {
    let folder = TestFolder::new();
    encode(&folder.path("photo.jpg"), GUID_ContainerFormatJpeg, &quarters(64, 32), 1, 0).unwrap();
    fs::write(folder.path("notes.txt"), "text").unwrap();
    fs::write(folder.path("other.no-such-kind"), "text").unwrap();
    fs::create_dir(folder.path("inner")).unwrap();
    let files: Vec<_> =
        ["photo.jpg", "notes.txt", "other.no-such-kind", "inner", "gone.jpg"].map(|n| folder.path(n)).into();
    let files: Vec<_> = files.into_iter().enumerate().collect();
    let told = Mutex::new(Vec::new());
    let names = ["System.Image.Dimensions", "System.DateCreated", "No.Such.Name"];
    read_properties(&files, &names, |number, texts| {
        told.lock().unwrap().push((number, texts));
        true
    })
    .unwrap();
    let told = told.into_inner().unwrap();
    assert_eq!(told.iter().map(|(number, _)| *number).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    assert!(told[0].1[0].contains("64") && told[0].1[0].contains("32"), "{told:?}");
    // The disk knows when each file was made, also where no handler does. Windows Server says nothing about folders.
    assert!(told[..3].iter().all(|(_, texts)| !texts[1].is_empty()), "{told:?}");
    assert!(told.iter().all(|(_, texts)| texts.len() == 3 && texts[2].is_empty()));
    assert!(told[4].1.iter().all(String::is_empty));
}

#[test]
fn it_stops_when_nobody_listens() {
    let folder = TestFolder::new();
    let files: Vec<_> = (0..5).map(|number| (number, folder.path("gone"))).collect();
    let count = Mutex::new(0);
    read_properties(&files, &["System.Title"], |_, _| {
        *count.lock().unwrap() += 1;
        false
    })
    .unwrap();
    assert_eq!(*count.lock().unwrap(), 1);
}
