//! The columns beside the names: which of them have room, what is in them, and changing them.

use backend_core::{
    items::SortBy,
    navigation::{Place, is_remote},
    settings::{ColumnId, ColumnView, ViewAs, move_column, show_column},
};
use gpui::{AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, div, px};

use crate::files::{
    FolderView,
    draw::{items::Frame, properties},
    sizes::{GAP, SIDE},
    words::{size_of, type_of},
};
use crate::ui::text::t;

/// Less than this and names cannot be told apart, so other columns make room. The icon is in it.
pub const NARROWEST_NAME: f32 = 200.;
const NARROWEST: f32 = 56.;
const WIDEST: f32 = 480.;
/// Where deleted items were, or where those of a list are. It is shown instead of the type.
const ORIGIN: f32 = 230.;
/// In a narrow pane these keep their room longest. The others follow in their order on screen.
const FIRST: [ColumnId; 3] = [ColumnId::Date, ColumnId::Size, ColumnId::Type];

/// A column for the menus that show and hide them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownColumn {
    pub id: ColumnId,
    pub label: SharedString,
    pub is_visible: bool,
}

/// What a column is called.
pub fn column_label(id: &ColumnId, cx: &App) -> SharedString {
    let key = match id {
        ColumnId::Checksum => "files.column.checksum",
        ColumnId::Git => "files.column.git",
        ColumnId::Type => "files.column.type",
        ColumnId::Date => "files.column.date",
        ColumnId::Size => "files.column.size",
        ColumnId::Property(name) => return properties::label(name, cx),
    };
    t(key).into()
}

impl FolderView {
    /// The width of a column, or `None` when it is hidden, means nothing here or has no room.
    pub(in crate::files) fn column_width(&self, id: &ColumnId) -> Option<f32> {
        self.fitting().find(|(other, _)| *other == id).map(|(_, width)| width)
    }

    /// The columns that are on screen, in their order there.
    pub(in crate::files) fn columns_shown(&self) -> impl Iterator<Item = (&ColumnId, f32)> {
        self.columns.iter().filter_map(|column| Some((&column.id, self.column_width(&column.id)?)))
    }

    /// What all columns leave for the icon and the name.
    pub(in crate::files) fn name_width(&self) -> f32 {
        self.left_by_columns() - self.added_width()
    }

    /// The same without the columns of add-ons, which only get the room that is left.
    pub(super) fn left_by_columns(&self) -> f32 {
        self.row_width() - self.fitting().map(|(_, width)| width + GAP).sum::<f32>()
    }

    fn row_width(&self) -> f32 {
        self.width - 2. * (self.edge() + SIDE)
    }

    /// The columns that have room, the most important first.
    fn fitting(&self) -> impl Iterator<Item = (&ColumnId, f32)> {
        let first = FIRST.iter().filter_map(|id| self.columns.iter().find(|column| column.id == *id));
        let others = self.columns.iter().filter(|column| !FIRST.contains(&column.id));
        let mut room = self.row_width() - NARROWEST_NAME;
        first.chain(others).filter_map(|column| Some((&column.id, self.wanted_width(column)?))).map_while(
            move |(id, width)| {
                room -= width + GAP;
                (room >= 0.).then_some((id, width))
            },
        )
    }

    fn wanted_width(&self, column: &ColumnView) -> Option<f32> {
        if self.view_as != ViewAs::Rows {
            return None;
        }
        let width = f32::from(column.width).clamp(NARROWEST, WIDEST);
        let Place::Folder(folder) = &self.place else {
            // There are no column names in the Recycle Bin, so nothing can be chosen there.
            let is_chosen = column.visible || !matches!(self.place, Place::List(_));
            return match column.id {
                ColumnId::Type => Some(ORIGIN),
                ColumnId::Date | ColumnId::Size => is_chosen.then_some(width),
                _ => None,
            };
        };
        let means_something = match column.id {
            ColumnId::Date | ColumnId::Size => true,
            ColumnId::Type => !self.is_split,
            ColumnId::Git => self.seen.show_git,
            ColumnId::Checksum | ColumnId::Property(_) => !is_remote(folder) && self.rows.archive.is_none(),
        };
        (column.visible && means_something).then_some(width)
    }

    /// Changes the width of a column, but leaves room for the names.
    pub(in crate::files) fn set_column(&mut self, id: &ColumnId, width: f32, cx: &mut Context<Self>) {
        // The folders of a list always have the same room.
        let Some(now) = self.column_width(id).filter(|_| self.can_choose(id)) else { return };
        let widest = (now + self.name_width() - NARROWEST_NAME).clamp(NARROWEST, WIDEST);
        if let Some(column) = self.columns.iter_mut().find(|column| column.id == *id) {
            column.width = width.clamp(NARROWEST, widest).round() as u16;
            self.view_changes(cx);
        }
    }

    /// Whether the user can change this column here. A list always shows the folders, and no more than date and size.
    fn can_choose(&self, id: &ColumnId) -> bool {
        !self.place.is_gathered() || matches!(id, ColumnId::Date | ColumnId::Size)
    }

    /// Every column of this folder, also the hidden ones.
    pub fn all_columns(&self, cx: &App) -> Vec<ShownColumn> {
        let of = |column: &ColumnView| ShownColumn {
            id: column.id.clone(),
            label: column_label(&column.id, cx),
            is_visible: column.visible,
        };
        self.columns.iter().filter(|column| self.can_choose(&column.id)).map(of).collect()
    }

    /// Whether a column was chosen, also when it has no room now.
    pub fn shows_column(&self, id: &ColumnId) -> bool {
        self.columns.iter().any(|column| column.visible && column.id == *id)
    }

    pub fn show_column(&mut self, id: &ColumnId, is_visible: bool, cx: &mut Context<Self>) {
        show_column(&mut self.columns, id, is_visible);
        self.columns_changed(cx);
    }

    /// Puts a column where another one is now.
    pub(in crate::files) fn move_column(&mut self, id: &ColumnId, to: &ColumnId, cx: &mut Context<Self>) {
        if id != to {
            move_column(&mut self.columns, id, to);
            self.columns_changed(cx);
        }
    }

    /// One place to the left or right, over the ones that are not on screen.
    pub(in crate::files) fn shift_column(&mut self, id: &ColumnId, is_right: bool, cx: &mut Context<Self>) {
        let shown: Vec<ColumnId> = self.columns_shown().map(|(id, _)| id.clone()).collect();
        let Some(at) = shown.iter().position(|other| other == id) else { return };
        let next = if is_right { at.checked_add(1) } else { at.checked_sub(1) };
        if let Some(next) = next.and_then(|next| shown.get(next)) {
            self.move_column(id, next, cx);
        }
    }

    fn columns_changed(&mut self, cx: &mut Context<Self>) {
        let columns = self.columns.clone();
        self.view_changed(move |settings| settings.columns = columns, cx);
        cx.notify();
    }

    /// What a row says beside the name.
    pub(in crate::files) fn cells(&self, position: usize, frame: &Frame) -> Vec<AnyElement> {
        let item = &self.rows.items[position];
        let color = if self.is_strong(position) { frame.colors.text } else { frame.colors.muted };
        let cell = |width: f32| -> Div {
            div().w(px(width)).flex_none().truncate().text_size(px(self.text)).text_color(color)
        };
        let of = |(id, width): (&ColumnId, f32)| match id {
            ColumnId::Type => match self.rows.bin.get(position) {
                Some(place) => self.origin(position, &place.original, cell(width)),
                None => self.marked(cell(width), SortBy::Type, item, type_of(item), frame),
            },
            ColumnId::Date => self.marked(cell(width), SortBy::Date, item, frame.dates.text(item, frame.now), frame),
            ColumnId::Size => {
                self.marked(cell(width).text_right(), SortBy::Size, item, size_of(item, self.total(position)), frame)
            }
            ColumnId::Checksum => self.sum(position, width),
            ColumnId::Git => self.git_cell(position, cell(width), &frame.colors).into_any_element(),
            ColumnId::Property(name) => cell(width).children(self.property(position, name)).into_any_element(),
        };
        self.columns_shown().map(of).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/columns.rs"]
mod tests;
