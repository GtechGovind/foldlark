use super::*;

/// The notes of a camera with one date, for either order of bytes.
fn tiff(is_little: bool, tag: u16, date: &str) -> Vec<u8> {
    let short = |value: u16| if is_little { value.to_le_bytes() } else { value.to_be_bytes() };
    let long = |value: u32| if is_little { value.to_le_bytes() } else { value.to_be_bytes() };
    let mut file = if is_little { b"II*\0".to_vec() } else { b"MM\0*".to_vec() };
    file.extend(long(8));
    // One entry that leads to the camera's part, then that part with the date.
    for (tag, kind, count, value) in [(0x8769, 4, 1, 26), (tag, 2, 20, 44)] {
        file.extend([short(1), short(tag), short(kind)].concat());
        file.extend([long(count), long(value), long(0)].concat());
    }
    file.extend(date.as_bytes());
    file.push(0);
    file
}

fn jpeg(notes: &[u8]) -> Vec<u8> {
    let mut file = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xe1];
    file.extend((notes.len() as u16 + 8).to_be_bytes());
    file.extend(b"Exif\0\0");
    file.extend(notes);
    file.extend([0xff, 0xda, 0, 2]);
    file
}

const DATE: &str = "2024:01:02 10:11:12";

#[test]
fn the_date_is_found_in_photos_and_raw_photos() {
    let date = taken_at(2024, 1, 2, 10, 11, 12);
    for is_little in [true, false] {
        for tag in [0x9003, 0x9004] {
            let notes = tiff(is_little, tag, DATE);
            assert_eq!(taken_in_photo(&notes), date);
            assert_eq!(taken_in_photo(&jpeg(&notes)), date);
        }
    }
}

#[test]
fn a_photo_that_says_no_date_or_a_wrong_one_has_none() {
    assert_eq!(taken_in_photo(&jpeg(&tiff(true, 0x0132, DATE))), None);
    for date in ["0000:00:00 00:00:00", "                   ", "2024-01-02T10:11:12", "2024:02:30 10:11:12"] {
        assert_eq!(taken_in_photo(&tiff(true, 0x9003, date)), None, "{date}");
    }
    assert_eq!(taken_in_photo(&[0xff, 0xd8, 0xff, 0xda, 0, 2]), None);
    assert_eq!(taken_in_photo(b""), None);
}

#[test]
fn damaged_files_never_stop_the_app() {
    let whole = jpeg(&tiff(true, 0x9003, DATE));
    for length in 0..whole.len() {
        taken_in_photo(&whole[..length]);
    }
    for at in 0..whole.len() {
        for value in [0, 1, 0x7f, 0xff] {
            let mut damaged = whole.clone();
            damaged[at] = value;
            taken_in_photo(&damaged);
            // Four at once make the largest numbers.
            let end = (at + 4).min(damaged.len());
            damaged[at..end].fill(value);
            taken_in_photo(&damaged);
        }
    }
}

#[test]
fn only_pictures_and_videos_are_worth_a_closer_look() {
    let mut stream = vec![0; 400];
    (stream[4], stream[196]) = (0x47, 0x47);
    let known: [&[u8]; 6] = [&[0xff, 0xd8], b"II*\0", b"\x89PNG\r\n", b"\0\0\0\x20ftypheic", b"RIFF", &stream];
    assert!(known.into_iter().all(is_media));
    let unknown: [&[u8]; 6] = [b"", b"G", b"GIF89a", b"a text in a file", &[0; 400], b"ftyp"];
    assert!(!unknown.into_iter().any(is_media));
}
