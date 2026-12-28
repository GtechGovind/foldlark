use super::*;

fn theirs() -> ExplorerChoices {
    ExplorerChoices {
        show_hidden: Some(true),
        show_endings: Some(false),
        compact: Some(true),
        as_icons: Some(true),
        icon_size: Some(100),
        sort: Some((SortBy::Date, true)),
        ..ExplorerChoices::default()
    }
}

#[test]
fn choices_come_over_where_the_user_made_none() {
    let mut settings = Settings { show_endings: true, icon_size: 128, ..Settings::default() };
    assert_eq!(settings.take_from_explorer(&theirs()), 6);
    assert!(settings.show_hidden && !settings.show_endings && settings.open_as == ViewAs::Icons);
    assert_eq!((settings.icon_size, settings.row_height), (128, COMPACT_ROW), "the own size stays");
    assert_eq!((settings.sort_by, settings.sort_descending), (SortBy::Date, true));
}

#[test]
fn a_second_import_changes_nothing_the_user_put_back() {
    let mut settings = Settings::default();
    settings.take_from_explorer(&theirs());
    settings.show_hidden = false;
    settings.sort_by = SortBy::default();
    let mine = settings.clone();
    assert_eq!(settings.take_from_explorer(&theirs()), 0);
    assert_eq!(settings, mine);
}

#[test]
fn an_own_direction_keeps_its_column() {
    let mut settings = Settings { sort_descending: true, ..Settings::default() };
    settings.take_from_explorer(&theirs());
    assert_eq!((settings.sort_by, settings.sort_descending), (SortBy::default(), true));
}

#[test]
fn a_pin_comes_over_once() {
    let mut settings = Settings::default();
    assert!(!settings.is_pin_taken(r"C:\a"));
    settings.pin_taken(r"C:\a");
    assert!(settings.is_pin_taken(r"c:\A"));
}
