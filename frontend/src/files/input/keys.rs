//! The keyboard in the list, and the actions of the file list.

use std::time::Instant;

use backend_core::{
    actions::ActionId,
    items::{Jump, SortBy},
    settings::{ColumnId, Typing, ViewAs},
};
use gpui::{Context, KeyDownEvent, Modifiers, Window, point, px};

use crate::app::Command;
use crate::files::FolderView;

/// One step of the actions that make icons larger or smaller.
const ZOOM: f32 = 1.25;

impl FolderView {
    /// Runs an action of the file list, such as sorting or selecting. False when it is not one of ours.
    pub fn action(&mut self, action: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match action {
            ActionId::ViewDetails => self.show_as(ViewAs::Rows, cx),
            ActionId::ViewIcons => self.show_as(ViewAs::Icons, cx),
            ActionId::ViewTiles => self.show_as(ViewAs::Tiles, cx),
            ActionId::ViewColumns => self.show_as(ViewAs::Columns, cx),
            ActionId::ViewFlat => self.toggle_flat(cx),
            ActionId::ViewNames => self.show_as(ViewAs::Names, cx),
            ActionId::LargerIcons => self.zoom(ZOOM, cx),
            ActionId::SmallerIcons => self.zoom(1. / ZOOM, cx),
            ActionId::SortByName => self.sort_by(SortBy::Name, cx),
            ActionId::SortByDate => self.sort_by(SortBy::Date, cx),
            ActionId::SortByType => self.sort_by(SortBy::Type, cx),
            ActionId::SortBySize => self.sort_by(SortBy::Size, cx),
            ActionId::FilterFolder => self.open_filter(window, cx),
            ActionId::GroupByDate => self.group_by(SortBy::Date, cx),
            ActionId::GroupByType => self.group_by(SortBy::Type, cx),
            ActionId::GroupBySize => self.group_by(SortBy::Size, cx),
            ActionId::GroupByName => self.group_by(SortBy::Name, cx),
            ActionId::FoldersFirst => self.toggle_folders_first(cx),
            ActionId::FitColumns => self.fit_all_columns(cx),
            ActionId::FoldGroups => self.fold_all(cx),
            ActionId::ShowHidden | ActionId::ShowSystem | ActionId::ShowEndings => self.toggle(action, cx),
            ActionId::ShowChecksums => {
                let is_shown = self.shows_column(&ColumnId::Checksum);
                self.show_column(&ColumnId::Checksum, !is_shown, cx);
            }
            ActionId::Refresh => self.refresh(window, cx),
            ActionId::SelectNext => self.select_with("down"),
            ActionId::SelectPrevious => self.select_with("up"),
            ActionId::SelectFirst => self.select_with("home"),
            ActionId::SelectLast => self.select_with("end"),
            ActionId::SelectAll => {
                // What was selected on the last visit must not come back over it while the folder loads.
                self.restore = None;
                self.selection.all(&self.rows.visible);
            }
            ActionId::SelectMatching => self.open_pick(window, cx),
            ActionId::InvertSelection => {
                self.restore = None;
                self.selection.invert(&self.rows.visible);
            }
            // The first Escape is for the selection, the next one for the filter.
            ActionId::ClearSelection if self.selection.count() == 0 && self.filter.is_some() => {
                self.close_filter(window, cx);
            }
            ActionId::ClearSelection => self.selection.clear(),
            ActionId::Rename => {
                let item = self.selection.selected(&self.rows.visible).next();
                if let Some(row) = item.and_then(|item| self.row_of(item)) {
                    self.start_rename(row, window, cx);
                }
            }
            _ => return self.view_action(action, cx),
        }
        self.selection_changed(cx);
        true
    }

    /// Selects the item before or after the current one, for the preview's arrow keys.
    pub fn select_beside(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(row) = self.selection.focused_row(&self.rows.visible) else { return };
        let next = if forward { row.checked_add(1) } else { row.checked_sub(1) };
        if let Some(next) = next.filter(|next| *next < self.rows.visible.len()) {
            self.selection.click(&self.rows.visible, next);
            self.selection_changed(cx);
        }
    }

    pub(in crate::files) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pen_left(cx);
        // Text boxes and column names have their own keys.
        if !self.focus.is_focused(window) {
            return;
        }
        let keys = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if key == "menu" || (key == "f10" && keys.shift) {
            self.menu_at_focus(window, cx);
        } else if keys.alt || keys.platform {
            return;
        } else if key == "space" && keys.control {
            if let Some(row) = self.selection.focused_row(&self.rows.visible) {
                self.selection.toggle(&self.rows.visible, row);
            }
        } else if !keys.modified() && (self.key_in_place(key, cx) || self.key_in_columns(key, window, cx)) {
            // A folder opened or closed, in the list or in the next column.
        } else if let Some(row) = self.row_for(key) {
            self.go_to(row, keys);
        } else {
            // Space alone opens the preview.
            let letters =
                event.keystroke.key_char.as_deref().filter(|letters| {
                    !keys.control && !letters.trim().is_empty() && !letters.contains(char::is_control)
                });
            let Some(letters) = letters else { return };
            match self.chosen.typing {
                Typing::Jump => self.type_to_jump(letters),
                Typing::Filter => self.type_to_filter(letters, window, cx),
            }
        }
        self.selection_changed(cx);
        cx.stop_propagation();
    }

    pub(in crate::files) fn go_to(&mut self, row: usize, keys: Modifiers) {
        self.restore = None;
        let visible = &self.rows.visible;
        match (keys.shift, keys.control) {
            (true, keep) => self.selection.range(visible, row, keep),
            (false, true) => self.selection.focus(visible, row),
            (false, false) => self.selection.click(visible, row),
        }
        self.jump = Jump::default();
        self.reveal(row);
    }

    fn select_with(&mut self, key: &str) {
        if let Some(row) = self.row_for(key) {
            self.go_to(row, Modifiers::none());
        }
    }

    /// Where a movement key leads.
    fn row_for(&self, key: &str) -> Option<usize> {
        let last = self.rows.visible.len().checked_sub(1)?;
        let bounds = self.scroll.0.borrow().base_handle.bounds();
        let height = f32::from(bounds.size.height);
        let high = self.lines_in_row() as isize;
        // The rows of one column of names, and how many a page has.
        let column = if self.is_sideways() { self.lines_down() as isize } else { 0 };
        let page = if self.is_sideways() {
            self.first_line(f32::from(bounds.size.width)).max(self.lines_down()) as isize
        } else {
            ((height / self.row_step()) as isize).max(1)
        };
        // The first key press only shows where the keyboard is.
        let now = self.selection.focused_row(&self.rows.visible);
        let go = |step: &dyn Fn(usize) -> usize| Some(now.map_or(0, step));
        match key {
            "home" => Some(0),
            "end" => Some(last),
            "up" => go(&|now| self.row_beside(now, -1)),
            "down" => go(&|now| self.row_beside(now, 1)),
            "pageup" => {
                go(&|now| if self.line_of(now) as isize <= page * high { 0 } else { self.row_beside(now, -page) })
            }
            "pagedown" => go(&|now| {
                let left = self.line_count() - self.line_of(now);
                if left as isize <= page * high { last } else { self.row_beside(now, page) }
            }),
            "left" if column > 0 => go(&|now| self.row_beside(now, -column)),
            "right" if column > 0 => go(&|now| self.row_beside(now, column)),
            "left" if self.is_grid() => go(&|now| now.saturating_sub(1)),
            "right" if self.is_grid() => go(&|now| (now + 1).min(last)),
            _ => None,
        }
    }

    fn type_to_jump(&mut self, letters: &str) {
        self.restore = None;
        let (items, visible) = (&self.rows.items, &self.rows.visible);
        let focused = self.selection.focused_row(visible);
        if let Some(row) = self.jump.letters(letters, Instant::now(), items, visible, focused) {
            self.selection.click(visible, row);
            self.reveal(row);
        }
    }

    fn menu_at_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = self.scroll.0.borrow().base_handle.bounds();
        let row = self.selection.focused_row(&self.rows.visible).unwrap_or(0);
        let corner = self.corner(self.line_of(row)) - self.offset();
        let down = corner.y + px(self.top() + self.row_step() / 2.);
        let down = down.max(px(0.)).min(bounds.size.height);
        let column = row - self.rows_from(self.line_of(row)).start;
        let across = f32::from(corner.x) + self.left() + column as f32 * self.tile_step();
        self.ask(Command::ShowMenu(bounds.origin + point(px(across + 40.), down)), window, cx);
    }
}
