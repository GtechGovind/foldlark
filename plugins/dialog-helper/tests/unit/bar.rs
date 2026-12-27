use std::path::Path;

use super::*;

fn read(folder: &str) -> String {
    let line = line(Path::new(folder));
    assert_eq!(line.last(), Some(&0));
    String::from_utf16(&line[..line.len() - 1]).unwrap()
}

#[test]
fn a_line_names_the_folder_and_where_it_is() {
    assert_eq!(read(r"C:\Work\Letters"), "Letters\tC:\\Work");
    assert_eq!(read(r"C:\R&D\A & B"), "A && B\tC:\\R&&D");
    assert_eq!(read(r"D:\"), "D:\\\t");
}
