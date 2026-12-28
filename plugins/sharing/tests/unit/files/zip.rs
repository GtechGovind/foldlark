use std::process::Command;

use super::*;
use crate::test_place::{TestPlace, noise};

#[test]
fn windows_unpacks_a_folder_as_it_was() {
    let place = TestPlace::new("zip");
    let photo = noise(3, 300_001);
    place.write("in/photo.jpg", &photo);
    place.write("in/empty.txt", b"");
    place.write("in/deep/er/ünï.txt", b"hello");
    fs::create_dir(place.join("in/nothing")).unwrap();

    let zip = Arc::new(Zip::inside(&place.join("in"), &|| false).unwrap());
    let mut bytes = Vec::new();
    zip.clone().read().read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len() as u64, zip.size());

    let file = place.write("out.zip", &bytes);
    fs::create_dir(place.join("out")).unwrap();
    // This one comes with Windows.
    let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
    let done = Command::new(tar).arg("-xf").arg(file).arg("-C").arg(place.join("out")).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    assert!(fs::read(place.join("out/photo.jpg")).unwrap() == photo);
    assert_eq!(fs::read(place.join("out/empty.txt")).unwrap(), b"");
    assert_eq!(fs::read(place.join("out/deep/er/ünï.txt")).unwrap(), b"hello");
    assert!(place.join("out/nothing").is_dir());
}

#[test]
fn an_empty_folder_is_a_valid_zip() {
    let place = TestPlace::new("empty");
    let zip = Arc::new(Zip::inside(&place, &|| false).unwrap());
    let mut bytes = Vec::new();
    zip.clone().read().read_to_end(&mut bytes).unwrap();
    assert_eq!((bytes.len(), zip.size()), (22, 22));
}

#[test]
fn the_size_of_a_large_zip_is_known_before() {
    let file = |name: &str, size| Entry { path: PathBuf::new(), name: name.into(), size, changed: [0; 4] };
    let size = Zip(vec![file("film.mkv", 5_000_000_000), file("after.txt", 1)]).size();
    assert_eq!(size, 58 + 5_000_000_000 + 24 + (39 + 1 + 16) + (54 + 20) + (55 + 12) + 56 + 20 + 22);
}

#[test]
fn two_items_with_one_name_both_come_along() {
    let place = TestPlace::new("same");
    let items = [place.write("one/A.txt", b"1"), place.write("two/a.txt", b"2"), place.join("one")];
    let zip = Zip::of(&items, &|| false).unwrap();
    let names: Vec<_> = zip.0.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["A.txt", "a (2).txt", "one/", "one/A.txt"]);
}
