//! Writes the list of a folder as text, for a spreadsheet or for other programs.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use super::{Item, ItemKind, calendar, day_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListForm {
    /// Columns below each other, for reading and printing.
    Text,
    Csv,
    Json,
}

impl ListForm {
    /// The ending of its files, without the dot.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Text => "txt",
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

/// One line of the list.
pub struct ListRow<'a> {
    pub path: &'a Path,
    pub item: &'a Item,
    /// Such as "Picture", in the user's language.
    pub kind: String,
}

/// The names of the columns: name, folder, type, size in bytes and when it was changed.
pub type Heads = [&'static str; 5];

/// `offset` is what the user's clock adds to world time, in seconds. JSON has world time.
pub fn write_items(form: ListForm, rows: &[ListRow], heads: Heads, offset: i64) -> String {
    match form {
        ListForm::Text => columns(rows, heads, offset),
        ListForm::Csv => table(rows, heads, offset),
        ListForm::Json => objects(rows),
    }
}

/// Such as "2026-12-28 14:05:09".
fn clock(time: Option<SystemTime>, offset: i64, between: char) -> String {
    let Some(time) = time else { return String::new() };
    let (year, month, day) = calendar(day_of(time, offset));
    let since = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs() as i64;
    let second = (since + offset).rem_euclid(24 * 60 * 60);
    format!("{year:04}-{month:02}-{day:02}{between}{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60)
}

fn size(item: &Item) -> String {
    if item.kind == ItemKind::Folder { String::new() } else { item.size.to_string() }
}

fn columns(rows: &[ListRow], [name, _, kind, bytes, changed]: Heads, offset: i64) -> String {
    let line = |row: &ListRow| {
        [row.item.name.clone(), row.kind.clone(), size(row.item), clock(row.item.modified, offset, ' ')]
    };
    let lines: Vec<_> =
        [[name, kind, bytes, changed].map(str::to_owned)].into_iter().chain(rows.iter().map(line)).collect();
    let wide = |at: usize| lines.iter().map(|line| line[at].chars().count()).max().unwrap_or(0);
    let (name, kind, bytes) = (wide(0), wide(1), wide(2));
    let line =
        |[a, b, c, d]: &[String; 4]| format!("{a:name$}  {b:kind$}  {c:>bytes$}  {d}").trim_end().to_owned() + "\r\n";
    lines.iter().map(line).collect()
}

fn table(rows: &[ListRow], heads: Heads, offset: i64) -> String {
    // Without this mark, spreadsheets read other letters than English ones wrongly.
    let mut text = String::from('\u{feff}');
    let mut add = |line: [&str; 5]| {
        let cells: Vec<String> = line.into_iter().map(cell).collect();
        text += &cells.join(",");
        text += "\r\n";
    };
    add(heads);
    for row in rows {
        let folder = row.path.parent().unwrap_or(Path::new("")).to_string_lossy();
        add([&row.item.name, &folder, &row.kind, &size(row.item), &clock(row.item.modified, offset, ' ')]);
    }
    text
}

/// A name such as "=1+1.txt" would be worked out as a formula, and formulas can start programs.
fn cell(text: &str) -> String {
    let is_formula =
        text.trim_start().starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']) || text.starts_with(['\t', '\r']);
    let text = if is_formula { format!("'{text}") } else { text.to_owned() };
    if text.contains(['"', ',', ';', '\n', '\r', '\t', '\'']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

fn objects(rows: &[ListRow]) -> String {
    let object = |row: &ListRow| {
        let is_folder = row.item.kind == ItemKind::Folder;
        let changed = row.item.modified.map(|_| clock(row.item.modified, 0, 'T') + "Z");
        json!({
            "name": row.item.name,
            "path": row.path.to_string_lossy(),
            "type": if is_folder { "folder" } else { "file" },
            "size": if is_folder { Value::Null } else { row.item.size.into() },
            "changed": changed,
        })
    };
    format!("{:#}\n", Value::Array(rows.iter().map(object).collect()))
}

#[cfg(test)]
#[path = "../../tests/unit/items/export.rs"]
mod tests;
