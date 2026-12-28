use super::*;
use crate::test_place::TestPlace;

fn save(place: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let mut file = Unfinished::begin(place, name, bytes.len() as u64).unwrap();
    file.write(bytes).unwrap();
    file.finish().unwrap()
}

#[test]
fn nothing_is_replaced_and_bad_names_stay_inside() {
    let place = TestPlace::new("names");
    place.write("a.txt", b"mine");
    assert_eq!(save(&place, "a.txt", b"one"), place.join("a (2).txt"));
    // Windows does not tell large letters from small ones.
    assert_eq!(save(&place, "A.TXT", b"two"), place.join("A (3).TXT"));
    assert_eq!(save(&place, r"..\..\a.txt", b"three"), place.join("a (4).txt"));
    assert_eq!(save(&place, "con", b"four"), place.join("_con"));
    assert_eq!(fs::read(place.join("a.txt")).unwrap(), b"mine");
    assert_eq!(fs::read(place.join("a (4).txt")).unwrap(), b"three");
    assert_eq!(place.names().len(), 5);
}

#[test]
fn a_file_that_is_not_whole_goes_away() {
    let place = TestPlace::new("partial");
    let mut file = Unfinished::begin(&place, "film.mp4", 100).unwrap();
    file.write(&[1; 60]).unwrap();
    assert_eq!((file.left(), place.names()), (40, vec!["film.mp4.part".to_owned()]));
    // Two of the same name at the same time.
    let other = Unfinished::begin(&place, "film.mp4", 0).unwrap();
    assert_eq!(other.finish().unwrap(), place.join("film.mp4"));
    drop(file);
    assert_eq!(place.names(), ["film.mp4"]);

    let mut file = Unfinished::begin(&place, "short", 2).unwrap();
    file.write(&[1]).unwrap();
    assert_eq!(file.finish().unwrap_err(), "damaged");
    let mut file = Unfinished::begin(&place, "long", 2).unwrap();
    assert_eq!(file.write(&[1; 3]), Err("damaged"));
    drop(file);
    assert_eq!(place.names(), ["film.mp4"]);
}

#[test]
fn windows_knows_that_it_came_from_outside() {
    let place = TestPlace::new("mark");
    let path = save(&place, "setup.exe", b"MZ");
    let mark = fs::read(format!("{}:Zone.Identifier", path.display())).unwrap();
    assert_eq!(mark, b"[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[test]
fn more_than_the_drive_has_is_refused() {
    let place = TestPlace::new("room");
    assert!(has_room(&place, 1));
    assert!(!has_room(&place, 1 << 60) && !has_room(&place, u64::MAX));
    assert!(Unfinished::begin(&place, "x", 1 << 60).is_err());
    assert!(place.names().is_empty());
}
