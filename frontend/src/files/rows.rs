//! Opens the folder and takes what the engine sends: new rows, or why there are none.

use std::{mem, time::Duration};

use backend_core::{
    items::{Jump, Selection},
    navigation::Place,
};
use backend_engine::files::{FolderEvent, Rows};
use gpui::{AppContext, Context, Task, Window};

use super::{FolderView, states::State};
use crate::app::Backend;

/// A folder that answers sooner than this never shows "Loading".
const SLOW: Duration = Duration::from_millis(300);

impl FolderView {
    /// Opens the place from the start. Everything of the old one is dropped first, which stops its work.
    pub(super) fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_rows(Rows::default(), cx);
        self.folder = None;
        self.selection = Selection::default();
        self.selected_size = 0;
        self.jump = Jump::default();
        self.not_watched = false;
        self.look_changed = false;
        self.pictures.clear(Some(window), cx);
        self.scroll_to(0.);
        self.state = State::Loading { is_slow: false };
        cx.notify();
        if self.place == Place::Home {
            self.reader = Task::ready(());
            return;
        }
        let (events, folder) = match Backend::engine(cx).files.open(&self.place, self.look.clone()) {
            Ok(opened) => opened,
            Err(_) => return self.state = State::Failed { code: "other", above: None },
        };
        self.folder = Some(folder);
        self.reader = cx.spawn_in(window, async move |this, cx| {
            let slow = cx.background_executor().timer(SLOW);
            let slow_view = this.clone();
            let _slow = cx.spawn(async move |cx| {
                slow.await;
                // The pane may be closed by now.
                let _ = slow_view.update(cx, |this, cx| {
                    if let State::Loading { is_slow } = &mut this.state {
                        *is_slow = true;
                        cx.notify();
                    }
                });
            });
            while let Some(event) = events.next().await {
                if this.update_in(cx, |this, window, cx| this.folder_event(event, window, cx)).is_err() {
                    break;
                }
            }
        });
    }

    pub(super) fn folder_event(&mut self, event: FolderEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FolderEvent::Rows(rows) => self.show(rows, window, cx),
            FolderEvent::NotWatched => self.not_watched = true,
            FolderEvent::Failed { code, above } => {
                self.replace_rows(Rows::default(), cx);
                self.selection = Selection::default();
                self.selection_changed(cx);
                if self.renaming.take().is_some() {
                    self.focus(window, cx);
                }
                self.folder = None;
                self.state = State::Failed { code, above };
            }
        }
        cx.notify();
    }

    /// Takes new rows and keeps the selection, the scroll and a rename on the same items.
    pub(super) fn show(&mut self, rows: Rows, window: &mut Window, cx: &mut Context<Self>) {
        let top_row = self.rows_from((self.scrolled() / self.row_height()) as usize).start;
        let top_line = self.line_of(top_row);
        let top = self.rows.visible.get(top_row).copied();
        let keyboard = self.selection.focused_row(&self.rows.visible);
        self.state = if rows.is_loading { State::Loading { is_slow: false } } else { State::Ready };
        self.replace_rows(rows, cx);

        let places = self.rows.places.take();
        let was_moved = places.is_some();
        if let Some(places) = places {
            let place = |item: usize| places.get(item).copied().flatten();
            self.selection.items_moved(&places);
            self.rename_moved(place, window, cx);
            let new_row = top.and_then(place).and_then(|item| self.row_of(item));
            // At the very top, new items should come into view instead of pushing the list down.
            if let Some(new_row) = new_row.filter(|_| self.scrolled() > 0.) {
                let moved = self.line_of(new_row) as f32 - top_line as f32;
                self.scroll_to(self.scrolled() + moved * self.row_height());
            }
        }
        self.selection.keep_visible(&self.rows.visible);
        // What had the keyboard was deleted. Its neighbour gets it, but is not selected, so a second
        // press of Delete does nothing.
        if let Some(row) = keyboard.filter(|_| was_moved)
            && self.selection.focused_row(&self.rows.visible).is_none()
            && let Some(last) = self.rows.visible.len().checked_sub(1)
        {
            self.selection.focus(&self.rows.visible, row.min(last));
        }
        if let Some((scroll, saved)) = self.restore.take() {
            self.selection = Selection::restore(&saved, &self.rows.items, &self.rows.visible);
            self.scroll_to(scroll);
            if scroll == 0. {
                self.reveal_focused();
            }
            if self.rows.is_loading {
                self.restore = Some((scroll, saved));
            }
        } else if mem::take(&mut self.look_changed) {
            self.scroll_to(0.);
            self.reveal_focused();
        }
        self.find_awaited(window, cx);
        self.selection_changed(cx);
    }

    /// Freeing 100,000 names takes longer than a frame may, so another thread does it.
    pub(super) fn replace_rows(&mut self, rows: Rows, cx: &mut Context<Self>) {
        let old = mem::replace(&mut self.rows, rows);
        self.pictures.rows_changed();
        // Rows under the pointer are other items now. The next move of the mouse looks again.
        self.pointer.over = None;
        if let Some(press) = &mut self.pointer.press {
            press.then_click = None;
        }
        cx.background_spawn(async move { drop(old) }).detach();
    }

    pub(super) fn find_awaited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, _)) = &self.awaited else { return };
        let Some(row) = self.rows.visible.iter().position(|&item| self.rows.items[item].name == *name) else { return };
        let rename = self.awaited.take().is_some_and(|(_, rename)| rename);
        self.selection.click(&self.rows.visible, row);
        self.reveal(row);
        self.selection_changed(cx);
        if rename {
            self.start_rename(row, window, cx);
        }
    }
}
