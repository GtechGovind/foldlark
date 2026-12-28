//! Opens the folder and takes what the engine sends: new rows, or why there are none.

use std::{collections::HashSet, mem, time::Duration};

use backend_core::{
    items::{Jump, Selection},
    navigation::Place,
};
use backend_engine::files::{FolderEvent, Rows};
use gpui::{AppContext, Context, Task, Window};

use super::{FolderView, cloud::Clouds, draw::states::State, views::Origin};
use crate::app::Backend;

/// A folder that answers sooner than this never shows placeholders.
const PATIENCE: Duration = Duration::from_millis(100);

/// Another PC gave no answer, or can no longer be reached.
fn is_silent(code: &str) -> bool {
    matches!(code, "timeout" | "network")
}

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
        self.clouds = Clouds::default();
        self.sums.clear();
        self.details.clear();
        self.added.clear();
        self.scroll_to(0.);
        self.state = State::Loading { waited: None };
        self.waiter = Task::ready(());
        (self.is_patient, self.rises) = (false, false);
        (self.bin_size, self.has_focused_row) = (0, false);
        self.loads += 1;
        self.follow_git(cx);
        self.origin = Origin::default();
        self.parents_follow(cx);
        cx.notify();
        if matches!(self.place, Place::Home | Place::Settings | Place::Tool(_)) {
            self.reader = Task::ready(());
            return;
        }
        let engine = Backend::engine(cx);
        let views = Some(engine.views.clone());
        let (events, folder) = match engine.files.open(&self.place, self.look.clone(), views) {
            Ok(opened) => opened,
            Err(_) => return self.state = State::Failed { code: "other", above: None },
        };
        self.folder = Some(folder);
        self.wait(cx);
        self.signing_in = Task::ready(());
        self.reader = cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                if this.update_in(cx, |this, window, cx| this.folder_event(event, window, cx)).is_err() {
                    break;
                }
            }
        });
    }

    /// Placeholders come after a moment. From then on the seconds are counted, until the folder is here.
    fn wait(&mut self, cx: &Context<Self>) {
        self.waiter = cx.spawn(async move |this, cx| {
            let mut pause = PATIENCE;
            for seconds in 0.. {
                cx.background_executor().timer(pause).await;
                pause = Duration::from_secs(1);
                let goes_on = this.update(cx, |this, cx| {
                    let State::Loading { waited } = &mut this.state else { return false };
                    *waited = Some(seconds);
                    cx.notify();
                    true
                });
                // The folder is here, or the pane is closed.
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        });
    }

    /// Gives up on a slow place. What is here already stays.
    pub(super) fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Only the folders below are left to read. The engine goes on watching what is here.
        if self.rows.below.is_flat
            && let Some(folder) = &self.folder
        {
            folder.stop_reading();
            return self.focus(window, cx);
        }
        self.folder = None;
        (self.reader, self.waiter) = (Task::ready(()), Task::ready(()));
        if self.rows.items.is_empty() {
            self.state = State::Failed { code: "stopped", above: None };
        } else {
            self.state = State::Ready;
            self.not_watched = true;
        }
        self.focus(window, cx);
        cx.notify();
    }

    pub(super) fn folder_event(&mut self, event: FolderEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FolderEvent::View(found) => self.take_view(found, cx),
            FolderEvent::Rows(rows) => self.show(rows, window, cx),
            FolderEvent::NotWatched => self.not_watched = true,
            FolderEvent::Failed { code, above } if is_silent(code) && !self.rows.items.is_empty() => {
                // What the other PC said last is worth more than an empty page.
                self.rows.is_last_known = true;
                (self.folder, self.waiter) = (None, Task::ready(()));
                self.state = State::Failed { code, above };
            }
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
        let top_row = self.rows_from(self.first_line(self.scrolled())).start;
        let top_line = self.line_of(top_row);
        let top = self.rows.visible.get(top_row).copied();
        let keyboard = self.selection.focused_row(&self.rows.visible);
        let waited = if let State::Loading { waited } = self.state { waited } else { None };
        self.rises |= waited.is_some() && self.rows.visible.is_empty() && !rows.visible.is_empty();
        if !rows.is_loading {
            self.state = State::Ready;
            self.waiter = Task::ready(());
        } else if !matches!(self.state, State::Loading { .. }) {
            self.state = State::Loading { waited: None };
            self.wait(cx);
        }
        let top_start = self.start_of(top_line);
        self.replace_rows(rows, cx);
        self.measure_names(cx);
        if self.place == Place::RecycleBin {
            self.bin_size = self.rows.items.iter().map(|item| item.size).sum();
        }

        let places = self.rows.places.take();
        let was_moved = places.is_some();
        if let Some(places) = places {
            let place = |item: usize| places.get(item).copied().flatten();
            self.selection.items_moved(&places);
            self.rename_moved(place, window, cx);
            let new_row = top.and_then(place).and_then(|item| self.row_of(item));
            // At the very top, new items should come into view instead of pushing the list down.
            if let Some(new_row) = new_row.filter(|_| self.scrolled() > 0.) {
                let moved = self.start_of(self.line_of(new_row)) - top_start;
                self.scroll_to(self.scrolled() + moved);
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
        self.pick_again(cx);
    }

    /// Freeing 100,000 names takes longer than a frame may, so another thread does it.
    pub(super) fn replace_rows(&mut self, rows: Rows, cx: &mut Context<Self>) {
        let old = mem::replace(&mut self.rows, rows);
        self.renamed = None;
        self.pictures.rows_changed();
        self.sums.rows_changed();
        self.added.rows_changed();
        // Rows under the pointer are other items now. The next move of the mouse looks again.
        self.pointer.over = None;
        if let Some(press) = &mut self.pointer.press {
            press.then_click = None;
            press.then_open = false;
        }
        cx.background_spawn(async move { drop(old) }).detach();
    }

    pub(super) fn find_awaited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((names, _)) = &self.awaited else { return };
        // The engine tells about new files in parts. Selecting only some of them would look like a mistake.
        let wanted: HashSet<&str> = names.iter().map(String::as_str).collect();
        let can_be = |item: usize| self.is_at_top(item) && self.renamed != Some(item);
        let is_wanted = |item: usize| can_be(item) && wanted.contains(self.rows.items[item].name.as_str());
        // A typed name may differ in capital letters, but one that fits exactly comes first.
        let is_like_it = |item: usize| {
            let other = &self.rows.items[item].name;
            let is_like = |name: &String| other.len() == name.len() && other.to_lowercase() == name.to_lowercase();
            can_be(item) && matches!(names.as_slice(), [name] if is_like(name))
        };
        let rows_of = |fits: &dyn Fn(usize) -> bool| -> Vec<usize> {
            (0..self.rows.visible.len()).filter(|row| fits(self.rows.visible[*row])).collect()
        };
        let rows = match (0..self.rows.items.len()).filter(|item| is_wanted(*item)).count() {
            0 => rows_of(&is_like_it),
            there if there < wanted.len() => return,
            _ => rows_of(&is_wanted),
        };
        // A filter may hide them.
        let Some(&row) = rows.first() else { return };
        let rename = self.awaited.take().is_some_and(|(_, rename)| rename);
        self.selection.these(&self.rows.visible, &rows);
        self.reveal(row);
        self.selection_changed(cx);
        if rename {
            self.start_rename(row, window, cx);
            self.name_new();
        }
    }
}
