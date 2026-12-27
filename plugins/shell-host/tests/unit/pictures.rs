use super::*;

#[test]
fn colours_become_plain() {
    let half = straight(vec![0, 64, 128, 128, 9, 8, 7, 255]);
    assert_eq!(half, [255, 127, 0, 128, 7, 8, 9, 255]);
    let old = straight(vec![1, 2, 3, 0]);
    assert_eq!(old, [3, 2, 1, 255]);
}

#[test]
fn an_icon_is_found_by_file_and_number() {
    for place in [r"%SystemRoot%\System32\shell32.dll,4", r#""C:\Windows\explorer.exe""#, "shell32.dll,-16769"] {
        let icon = icon_at(place).unwrap_or_else(|| panic!("no icon at {place}"));
        assert!(icon.is_whole(ICON), "{place}");
    }
    assert_eq!(icon_at(r"C:\no-such-folder-7f3a\a.exe,0"), None);
    assert_eq!(icon_at(""), None);
}

#[test]
fn numbers_in_place_of_a_picture_are_none() {
    for number in -1..=11 {
        assert_eq!(from_menu(HBITMAP(number as *mut _)), None);
    }
}

#[test]
fn texts_inside_programs_are_read() {
    assert!(!full_text("@shell32.dll,-8506").is_empty());
    assert_eq!(full_text("plain"), "plain");
    assert_eq!(full_text("@no-such-file-7f3a.dll,-1"), "");
}
