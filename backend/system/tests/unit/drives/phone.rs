use backend_core::items::taken_at;

use super::*;

#[test]
fn a_date_of_windows_becomes_a_time_on_the_phone() {
    // The 2nd of January 2024 at 10:11:12.
    let days = 45_293. + (10. * 3600. + 11. * 60. + 12.) / DAY;
    assert_eq!(taken_of(days), taken_at(2024, 1, 2, 10, 11, 12));
    for none in [0., -5., 25_569., f64::NAN, f64::INFINITY, 1e12] {
        assert_eq!(taken_of(none), None);
    }
}

/// Only asks, so it works with and without a phone on the PC.
#[test]
fn the_list_of_phones_has_no_drives_and_a_wrong_id_is_an_error() {
    let phones = list_phones().unwrap();
    assert!(phones.iter().all(|phone| !phone.id.to_lowercase().contains(DRIVES)));
    assert!(OpenPhone::open("no such phone").is_err());
}

#[test]
fn a_memory_card_of_a_camera_is_known_by_its_folder() {
    let root = std::env::temp_dir().join(format!("foldlark-card-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    assert!(!has_camera_folder(&root));
    std::fs::create_dir_all(root.join("DCIM")).unwrap();
    assert!(has_camera_folder(&root));
    std::fs::remove_dir_all(&root).unwrap();
}
