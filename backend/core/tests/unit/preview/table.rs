use super::*;

fn rows(text: &str) -> Vec<Vec<String>> {
    Table::read(text).rows
}

#[test]
fn cells_in_quotes_hold_anything() {
    let text = "name,said\r\nAnna,\"Hello, \"\"you\"\"\nagain\"\r\n,\"\"\n";
    assert_eq!(rows(text), [vec!["name", "said"], vec!["Anna", "Hello, \"you\"\nagain"], vec!["", ""]]);
    // Without the last quote.
    assert_eq!(rows("a,\"b"), [["a", "b"]]);
    assert_eq!(rows("5\" pipe,x"), [["5\" pipe", "x"]]);
}

#[test]
fn the_sign_between_cells_is_found() {
    assert_eq!(rows("a;b\n1,5;2\n"), [["a", "b"], ["1,5", "2"]]);
    assert_eq!(rows("a\tb\n1\t2"), [["a", "b"], ["1", "2"]]);
    assert_eq!(rows("one column\nonly"), [["one column"], ["only"]]);
    assert!(rows("").is_empty());
}

#[test]
fn rows_can_be_longer_than_others() {
    let table = Table::read("a,b\n1,2,3\n\n4");
    assert_eq!((table.columns, table.rows.len(), table.is_cut), (3, 4, false));
}

#[test]
fn large_tables_are_cut() {
    let table = Table::read(&"x,y\n".repeat(MAX_ROWS + 5));
    assert!(table.is_cut && table.rows.len() == MAX_ROWS);
    let table = Table::read(&format!("{}\n{}", ",".repeat(1000), "é".repeat(5000)));
    assert!(table.is_cut && table.columns == MAX_COLUMNS && table.rows[1][0].chars().count() == MAX_CELL);
}
