use super::*;
use crate::settings::View;

fn ids(columns: &[ColumnView]) -> Vec<String> {
    columns.iter().map(|column| column.id.clone().into()).collect()
}

#[test]
fn the_list_keeps_order_width_and_what_is_shown() {
    let artist = ColumnId::Property("System.Music.Artist".into());
    let mut settings = Settings::default();
    settings.show_column(&artist, true);
    settings.show_column(&ColumnId::Type, false);
    settings.columns[4].width = 88;
    move_column(&mut settings.columns, &artist, &ColumnId::Date);
    let text = serde_json::to_string(&settings).unwrap();
    let again: Settings = serde_json::from_str(&text).unwrap();
    assert_eq!(again.columns, settings.columns);
    assert_eq!(ids(&again.columns), ["checksum", "git", "type", "System.Music.Artist", "date", "size"]);
    assert_eq!((again.columns[5].width, again.shows_column(&artist)), (88, true));
    assert!(!again.shows_column(&ColumnId::Type) && !again.shows_column(&ColumnId::Checksum));
    // To the right it goes behind the other one, to the left before it.
    move_column(&mut settings.columns, &artist, &ColumnId::Size);
    assert_eq!(ids(&settings.columns)[3..], ["date", "size", "System.Music.Artist"]);
    // Hiding one that is not there does nothing.
    settings.show_column(&ColumnId::Property("System.Title".into()), false);
    assert_eq!(settings.columns.len(), 6);
}

#[test]
fn views_from_before_the_list_still_open() {
    let widths: View = serde_json::from_str(r#"{ "columns": [150, 160, 170] }"#).unwrap();
    let width = |id| widths.columns.iter().find(|column| column.id == id).unwrap().width;
    assert_eq!([ColumnId::Date, ColumnId::Type, ColumnId::Size].map(width), [150, 160, 170]);
    for text in [r#"{ "columns": null }"#, "{}"] {
        assert_eq!(serde_json::from_str::<View>(text).unwrap().columns, usual_columns());
    }
}

#[test]
fn a_list_written_by_hand_is_made_whole() {
    let text = r#"{ "columns": [{ "id": "size", "visible": true }, { "id": "size", "width": 5 }, { "id": "date" }] }"#;
    let view: View = serde_json::from_str(text).unwrap();
    assert_eq!(ids(&view.columns), ["checksum", "git", "type", "size", "date"]);
    let shown: Vec<_> = view.columns.iter().filter(|column| column.visible).map(|column| &column.id).collect();
    assert_eq!(shown, [&ColumnId::Size]);
    let many = (0..500).map(|n| ColumnView { id: ColumnId::Property(n.to_string()), width: 1, visible: true });
    assert!(complete(many.collect()).len() <= MOST + 5);
}
