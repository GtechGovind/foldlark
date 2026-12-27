//! The keyboard in the list, and the actions of the file list.

use std::time::Instant;

use backend_core::{
    actions::ActionId,
    items::{Jump, SortBy},
};
use gpui::{Context, KeyDownEvent, Modifiers, Window, point, px};

use super::{FolderView, items::PAD};
use crate::app::Command;

/// One step of the actions that make icons larger or smaller.
const ZOOM: f32 = 1.25;

impl FolderView {
    /// Runs an action of the file list, such as sorting or selecting. False when it is not one of ours.
    pub fn action(&mut self, action: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match action {
            ActionId::ViewDetails => self.show_icons(None, cx),
            ActionId::ViewIcons => self.show_icons(Some(self.last_icons), cx),
            ActionId::LargerIcons => self.zoom(ZOOM, cx),
            ActionId::SmallerIcons => self.zoom(1. / ZOOM, cx),
            ActionId::SortByName => self.sort_by(SortBy::Name, cx),
            ActionId::SortByDate => self.sort_by(SortBy::Date, cx),
            ActionId::SortByType => self.sort_by(SortBy::Type, cx),
            ActionId::SortBySize => self.sort_by(SortBy::Size, cx),
            ActionId::FilterFolder => self.open_filter(window, cx),
            ActionId::ShowHidden | ActionId::ShowSystem | ActionId::ShowEndings => self.toggle(action, window, cx),
            ActionId::Refresh => self.refresh(window, cx),
            ActionId::SelectAll => self.selection.all(&self.rows.visible),
            ActionId::InvertSelection => self.selection.invert(&self.rows.visible),
            ActionId::ClearSelection => self.selection.clear(),
            ActionId::Rename => {
                let item = self.selection.selected(&self.rows.visible).next();
                if let Some(row) = item.and_then(|item| self.row_of(item)) {
                    self.start_rename(row, window, cx);
                }
            }
            _ => return false,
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

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
        } else if let Some(row) = self.row_for(key) {
            self.go_to(row, keys);
        } else {
            // Space alone opens the preview.
            let letters =
                event.keystroke.key_char.as_deref().filter(|letters| {
                    !keys.control && !letters.trim().is_empty() && !letters.contains(char::is_control)
                });
            let Some(letters) = letters else { return };
            self.type_to_jump(letters);
        }
        self.selection_changed(cx);
        cx.stop_propagation();
    }

    fn go_to(&mut self, row: usize, keys: Modifiers) {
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

    /// Where a movement key leads.
    fn row_for(&self, key: &str) -> Option<usize> {
        let last = self.rows.visible.len().checked_sub(1)?;
        let across = self.in_a_row();
        let height = f32::from(self.scroll.0.borrow().base_handle.bounds().size.height);
        let page = ((height / self.row_height()) as usize).max(1) * across;
        let now = self.selection.focused_row(&self.rows.visible);
        let (step, is_down) = match key {
            "home" => return Some(0),
            "end" => return Some(last),
            "up" => (across, false),
            "down" => (across, true),
            "pageup" => (page, false),
            "pagedown" => (page, true),
            "left" if self.icons.is_some() => (1, false),
            "right" if self.icons.is_some() => (1, true),
            _ => return None,
        };
        // The first key press only shows where the keyboard is.
        let Some(now) = now else { return Some(0) };
        Some(if is_down {
            // The last line of icons may be shorter. From the line above it, Down goes to its end.
            if now + step > last && now / across == last / across { now } else { (now + step).min(last) }
        } else {
            now.checked_sub(step).unwrap_or(if step == across { now } else { 0 })
        })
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
        let down = (row / self.in_a_row()) as f32 * self.row_height() + PAD - self.scrolled() + self.row_height() / 2.;
        let down = px(down).max(px(0.)).min(bounds.size.height);
        let across = if self.icons.is_some() { (row % self.in_a_row()) as f32 * self.tile_width() } else { 0. };
        self.ask(Command::ShowMenu(bounds.origin + point(px(across + 40.), down)), window, cx);
    }
}
