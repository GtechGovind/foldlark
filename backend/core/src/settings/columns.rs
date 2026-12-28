//! The columns beside the names: which ones there are, in what order, how wide, and which of them are shown.

use serde::{Deserialize, Deserializer, Serialize};

use super::Settings;
use crate::items::SortBy;

/// A list with more columns was not made by the app, and would only slow the folder down.
const MOST: usize = 40;

/// One column beside the names. The place in the list is its place on screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnView {
    pub id: ColumnId,
    /// In pixels.
    #[serde(default = "usual_width")]
    pub width: u16,
    #[serde(default)]
    pub visible: bool,
}

/// What a column says about each item.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ColumnId {
    /// The SHA-256 checksum.
    Checksum,
    /// How the item differs from the last commit.
    Git,
    Type,
    Date,
    Size,
    /// A detail that Windows knows, by Windows' own name for it, such as "System.Music.Artist".
    Property(String),
}

/// Our own columns with their usual widths, in their usual order.
const OWN: [(ColumnId, u16, bool); 5] = [
    (ColumnId::Checksum, 130, false),
    (ColumnId::Git, 120, false),
    (ColumnId::Type, 120, true),
    (ColumnId::Date, 96, true),
    (ColumnId::Size, 72, true),
];

fn usual_width() -> u16 {
    120
}

/// The columns of a folder that nobody changed.
pub fn usual_columns() -> Vec<ColumnView> {
    OWN.map(|(id, width, visible)| ColumnView { id, width, visible }).into()
}

/// The same list without doubles, and with our own columns that it lacks at the start, hidden.
pub fn complete(mut columns: Vec<ColumnView>) -> Vec<ColumnView> {
    let mut seen: Vec<ColumnId> = Vec::new();
    columns.retain(|column| {
        let is_new = !seen.contains(&column.id) && seen.len() < MOST;
        seen.extend(is_new.then(|| column.id.clone()));
        is_new
    });
    let missing = usual_columns().into_iter().filter(|column| !seen.contains(&column.id));
    let missing: Vec<_> = missing.map(|column| ColumnView { visible: false, ..column }).collect();
    columns.splice(0..0, missing);
    columns
}

/// Reads the list. Before there was one, a view had only the widths of date, type and size, or nothing.
pub(super) fn read<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<ColumnView>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Widths([u16; 3]),
        List(Vec<ColumnView>),
        Nothing(()),
    }
    Ok(match Saved::deserialize(from)? {
        Saved::List(columns) => complete(columns),
        Saved::Nothing(()) => usual_columns(),
        Saved::Widths([date, kind, size]) => {
            let mut columns = usual_columns();
            for column in &mut columns {
                match column.id {
                    ColumnId::Date => column.width = date,
                    ColumnId::Type => column.width = kind,
                    ColumnId::Size => column.width = size,
                    _ => {}
                }
            }
            columns
        }
    })
}

/// Shows a column or hides it. One that was not in the list comes to its end.
pub fn show_column(columns: &mut Vec<ColumnView>, id: &ColumnId, visible: bool) {
    match columns.iter_mut().find(|column| column.id == *id) {
        Some(column) => column.visible = visible,
        None if visible => columns.push(ColumnView { id: id.clone(), width: usual_width(), visible }),
        None => {}
    }
}

/// Moves a column to the place that another one has now.
pub fn move_column(columns: &mut Vec<ColumnView>, id: &ColumnId, to: &ColumnId) {
    let place = |id: &ColumnId| columns.iter().position(|column| column.id == *id);
    if let (Some(from), Some(to)) = (place(id), place(to)) {
        let column = columns.remove(from);
        columns.insert(to, column);
    }
}

impl ColumnId {
    /// The same column as something to sort by. Windows' details and what takes long to find out cannot sort.
    pub fn sorts(&self) -> Option<SortBy> {
        match self {
            Self::Type => Some(SortBy::Type),
            Self::Date => Some(SortBy::Date),
            Self::Size => Some(SortBy::Size),
            Self::Checksum | Self::Git | Self::Property(_) => None,
        }
    }
}

impl From<String> for ColumnId {
    fn from(name: String) -> Self {
        match name.as_str() {
            "checksum" => Self::Checksum,
            "git" => Self::Git,
            "type" => Self::Type,
            "date" => Self::Date,
            "size" => Self::Size,
            _ => Self::Property(name),
        }
    }
}

impl From<ColumnId> for String {
    fn from(id: ColumnId) -> Self {
        match id {
            ColumnId::Checksum => "checksum".into(),
            ColumnId::Git => "git".into(),
            ColumnId::Type => "type".into(),
            ColumnId::Date => "date".into(),
            ColumnId::Size => "size".into(),
            ColumnId::Property(name) => name,
        }
    }
}

impl Settings {
    /// Whether folders that nothing else is known about show this column.
    pub fn shows_column(&self, id: &ColumnId) -> bool {
        self.columns.iter().any(|column| column.visible && column.id == *id)
    }

    pub fn show_column(&mut self, id: &ColumnId, visible: bool) {
        show_column(&mut self.columns, id, visible);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/columns.rs"]
mod tests;
