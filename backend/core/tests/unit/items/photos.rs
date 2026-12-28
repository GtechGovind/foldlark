use super::*;

const NOON: i64 = 12 * 60 * 60;

#[test]
fn photos_and_videos_are_known_by_their_ending() {
    assert!(ENDINGS.is_sorted());
    for name in ["a.jpg", "A.JPG", "b.heic", "c.CR3", "clip.mov", "x.y.mp4"] {
        assert!(is_photo(name), "{name}");
    }
    for name in ["jpg", ".jpg", "a.txt", "a.thm", "a", "", "a.jpg.exe"] {
        assert!(!is_photo(name), "{name}");
    }
}

#[test]
fn a_day_goes_there_and_back() {
    assert_eq!(taken_at(1985, 1, 1, 0, 0, 0), Some(5_479 * DAY));
    assert_eq!(taken_at(2024, 2, 29, 12, 0, 0), Some(19_782 * DAY + NOON));
    for day in 5_479..40_000 {
        let (year, month, of_month) = calendar(day);
        assert_eq!(taken_at(year, month as i64, of_month, 0, 0, 0), Some(day * DAY));
    }
    for (year, month, day, hour) in
        [(2023, 2, 29, 0), (2024, 4, 31, 0), (0, 0, 0, 0), (1980, 1, 1, 0), (2024, 13, 1, 0), (2024, 1, 1, 24)]
    {
        assert_eq!(taken_at(year, month, day, hour, 0, 0), None);
    }
}

#[test]
fn names_of_phones_and_programs_tell_the_day() {
    let day = taken_at(2024, 1, 2, 0, 0, 0);
    let time = taken_at(2024, 1, 2, 10, 11, 12);
    for name in [
        "IMG_20240102_101112.jpg",
        "PXL_20240102_101112345.jpg",
        "20240102101112.mp4",
        "Screenshot 2024-01-02 101112.png",
        "Screenshot_2024-01-02-10-11-12.png",
        "WhatsApp Image 2024-01-02 at 10.11.12.jpeg",
        "signal-2024-01-02-101112_002.jpeg",
    ] {
        assert_eq!(taken_in_name(name), time, "{name}");
    }
    for name in ["IMG-20240102-WA0001.jpg", "2024-01-02", "2024-01-02 Beach", "20240102_999999.jpg"] {
        assert_eq!(taken_in_name(name), day, "{name}");
    }
    for name in ["IMG_0001.JPG", "DSC01234.ARW", "12345678.jpg", "20241399.jpg", "1700000000000.jpg", "2024.jpg", ""] {
        assert_eq!(taken_in_name(name), None, "{name}");
    }
}

#[test]
fn folders_sort_by_day() {
    let folders = |taken: Option<Taken>| day_folders(taken.unwrap());
    assert_eq!(folders(taken_at(2024, 1, 2, 23, 59, 59)), ["2024", "2024-01-02"]);
    assert_eq!(taken_in_name(&folders(taken_at(2024, 11, 30, 5, 0, 0))[1]), taken_at(2024, 11, 30, 0, 0, 0));
}
