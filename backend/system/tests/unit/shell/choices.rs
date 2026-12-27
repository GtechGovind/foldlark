use windows::Win32::System::Registry::{REG_BINARY, REG_DWORD};

use super::{super::registry::tests::TestHive, *};

/// As Windows writes it for one column.
fn sort(column: u8, direction: i32) -> Vec<u8> {
    let mut data = vec![0; 16];
    data.extend([1, 0, 0, 0]);
    data.extend(FILE_COLUMNS);
    data.extend([column, 0, 0, 0]);
    data.extend(direction.to_le_bytes());
    data
}

fn folder(hive: &TestHive, name: &str, mode: u32, icon_size: u32, sort: &[u8]) {
    let place = format!(r"{VIEWS}\{name}\Shell\{{5C4F28B5}}");
    hive.set(&place, "LogicalViewMode", REG_DWORD, &mode.to_le_bytes());
    hive.set(&place, "IconSize", REG_DWORD, &icon_size.to_le_bytes());
    hive.set(&place, "Sort", REG_BINARY, sort);
}

#[test]
fn options_and_the_most_common_view_are_read() {
    let hive = TestHive::new();
    let option = |name, value: u32| hive.set(&format!(r"{EXPLORER}\Advanced"), name, REG_DWORD, &value.to_le_bytes());
    option("Hidden", 1);
    option("HideFileExt", 1);
    option("LaunchTo", 3);
    hive.set(EXPLORER, "ShellState", REG_BINARY, &[0x24, 0, 0, 0, 0x1E, 0x28]);
    folder(&hive, "1", 3, 96, &sort(14, -1));
    folder(&hive, "2", 3, 96, &sort(14, -1));
    folder(&hive, "3", 3, 48, &sort(10, 1));
    folder(&hive, "4", 1, 16, &sort(10, 1)[..30]);
    // Written by something else, and no view of a folder.
    hive.set(&format!(r"{VIEWS}\5\Shell"), "x", REG_BINARY, &[1]);
    let found = explorer_choices(hive.root()).unwrap();
    let expected = ExplorerChoices {
        show_hidden: Some(true),
        show_endings: Some(false),
        one_click: Some(true),
        starts_in_downloads: Some(true),
        as_icons: Some(true),
        icon_size: Some(96),
        sort: Some((SortBy::Date, true)),
        ..ExplorerChoices::default()
    };
    assert_eq!(found, expected);
}

#[test]
fn an_untouched_file_explorer_says_nothing() {
    assert_eq!(explorer_choices(TestHive::new().root()).unwrap(), ExplorerChoices::default());
}

#[test]
fn the_pins_of_this_pc_are_whole_paths() {
    // Only reads. How many there are depends on the PC.
    for pin in explorer_pins().unwrap() {
        assert!(pin.is_absolute(), "a pin is no whole path");
    }
}
