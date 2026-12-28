use super::*;

const HEADS: Heads = ["Name", "Folder", "Type", "Size", "Changed"];

fn write(form: ListForm, items: &[Item], offset: i64) -> String {
    let paths: Vec<_> = items.iter().map(|item| Path::new(r"C:\a, b").join(&item.name)).collect();
    let rows: Vec<_> =
        items.iter().zip(&paths).map(|(item, path)| ListRow { path, item, kind: "Text".into() }).collect();
    write_items(form, &rows, HEADS, offset)
}

fn item(name: &str, kind: ItemKind) -> Item {
    // December 28 2026, 23:30:05
    let modified = Some(UNIX_EPOCH + Duration::from_secs(1_798_500_605));
    Item { name: name.into(), kind, size: 1234, modified, hidden: false, system: false, cloud_only: false }
}

#[test]
fn a_table_never_holds_a_formula() {
    let items = ["=cmd|'/c calc'!A1", "+1", "-a.txt", "@x", " =1", "a \"b\", c.txt", "plain.txt"]
        .map(|name| item(name, ItemKind::File));
    let text = write(ListForm::Csv, &items, 0);
    let first: Vec<&str> = text.lines().skip(1).map(|line| line.split(",\"C:").next().unwrap()).collect();
    assert_eq!(
        first,
        [
            "\"'=cmd|'/c calc'!A1\"",
            "\"'+1\"",
            "\"'-a.txt\"",
            "\"'@x\"",
            "\"' =1\"",
            "\"a \"\"b\"\", c.txt\"",
            "plain.txt"
        ]
    );
    assert!(text.starts_with("\u{feff}Name,Folder,Type,Size,Changed\r\n"));
    assert!(text.ends_with("plain.txt,\"C:\\a, b\",Text,1234,2026-12-28 23:30:05\r\n"), "{text}");
}

#[test]
fn text_has_columns_and_the_users_own_time() {
    let text = write(ListForm::Text, &[item("ä.txt", ItemKind::File), item("folder", ItemKind::Folder)], 60 * 60);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Name    Type  Size  Changed",
            "ä.txt   Text  1234  2026-12-29 00:30:05",
            "folder  Text        2026-12-29 00:30:05"
        ]
    );
}

#[test]
fn other_programs_can_read_the_json() {
    let mut unknown = item("b \"c\".txt", ItemKind::File);
    unknown.modified = None;
    let text = write(ListForm::Json, &[item("a", ItemKind::Folder), unknown], 60 * 60);
    let all: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&all[0]["type"], &all[0]["size"]), (&json!("folder"), &Value::Null));
    assert_eq!(all[0]["changed"], "2026-12-28T23:30:05Z");
    assert_eq!((&all[1]["path"], &all[1]["size"]), (&json!("C:\\a, b\\b \"c\".txt"), &json!(1234)));
    assert_eq!(all[1]["changed"], Value::Null);
}
