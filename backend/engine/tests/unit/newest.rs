use std::path::PathBuf;

use super::*;
use crate::operations::test_place::Place;

fn write(place: &Place, name: &str, hours_ago: u64) -> PathBuf {
    let path = place.file(name, "text");
    let time = SystemTime::now() - Duration::from_secs(hours_ago * 3600);
    fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
    path
}

#[test]
fn the_newest_files_come_first_and_private_ones_never() {
    let place = Place::new();
    let one = write(&place, "e/DCIM/100/one.jpg", 1);
    let two = write(&place, "e/two.txt", 2);
    let three = write(&place, "e/deep/er/three", 3);
    write(&place, "e/four", 4);
    write(&place, "e/.secret/key", 0);
    write(&place, "e/System Volume Information/log", 0);
    write(&place, "e/never.txt", 0);
    // An hour ahead: the clock of the camera is wrong.
    let ahead = place.file("e/ahead", "text");
    let time = SystemTime::now() + Duration::from_secs(3600);
    fs::File::options().write(true).open(ahead).unwrap().set_modified(time).unwrap();
    let find = |count, stopped: bool| {
        let hidden = |path: &Path| path.ends_with("never.txt");
        let found = newest(&place.path("e"), count, SystemTime::now(), &hidden, &|| stopped);
        found.into_iter().map(|(path, _)| path).collect::<Vec<_>>()
    };
    assert_eq!(find(3, false), [one, two, three]);
    assert_eq!(find(9, false).len(), 4);
    assert!(find(3, true).is_empty());
    assert!(newest(&place.path("gone"), 3, SystemTime::now(), &|_| false, &|| false).is_empty());
}
