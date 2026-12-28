//! The folders above the open one, each in a column to its left.
//!
//! The open folder itself stays the list it always is, so everything works in it as in the other views. Going into a
//! folder opens it as the next column on the right, and after the last one comes the panel with the preview.

use backend_core::{
    items::{Item, ItemPath, Kind},
    logs::{Job, events},
    navigation::Place,
    settings::ViewAs,
};
use backend_engine::files::{FolderEvent, Look, OpenFolder, Rows};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, Task, UniformListScrollHandle, Window, div, prelude::FluentBuilder, px,
    uniform_list,
};

use super::{FolderView, draw::icons::kind_icon, sizes::SMALL_ICON};
use crate::{
    app::{Backend, Command},
    ui::theme::colors,
};

/// How wide each column of a parent is, with the line beside it.
const COLUMN: f32 = 220.;
/// The open folder never gets less than this.
const OWN: f32 = 300.;
/// More would only push the open folder away.
const MOST: usize = 4;

/// The columns to the left of the open folder.
#[derive(Default)]
pub struct Parents {
    /// The farthest one first.
    columns: Vec<Column>,
    /// How wide all columns are together with the open folder.
    room: f32,
    /// The next folder is shown in columns too, whatever it remembers. Otherwise they would end at every step.
    pub stays: bool,
    /// Logs one change of the columns, until all of them are here.
    job: Option<Job>,
}

struct Column {
    folder: ItemPath,
    rows: Rows,
    scroll: UniformListScrollHandle,
    /// The user has not moved it yet, so it shows the folder that is open to its right.
    is_new: bool,
    /// Dropping them stops the reading.
    _open: Option<OpenFolder>,
    _reader: Task<()>,
}

impl FolderView {
    /// How much of the pane the columns on the left take.
    pub(super) fn parents_width(&self) -> f32 {
        self.parents.columns.len() as f32 * COLUMN
    }

    /// Call it with the width of the open folder's list whenever that changes.
    pub(super) fn room_changed(&mut self, own: f32, cx: &mut Context<Self>) {
        self.parents.room = own + self.parents_width();
        self.parents_follow(cx);
    }

    /// The folders that should be in the columns now, the farthest one first.
    fn wanted_parents(&self) -> Vec<ItemPath> {
        let Place::Folder(folder) = &self.place else { return Vec::new() };
        if self.view_as != ViewAs::Columns || self.is_split {
            return Vec::new();
        }
        let count = ((self.parents.room - OWN).max(0.) / COLUMN) as usize;
        let mut parents: Vec<_> = folder.ancestors().skip(1).take(count.min(MOST)).map(ItemPath::from).collect();
        parents.reverse();
        parents
    }

    /// Opens the columns that are missing and drops those that are not above the open folder any more.
    pub(super) fn parents_follow(&mut self, cx: &mut Context<Self>) {
        let wanted = self.wanted_parents();
        if self.parents.columns.iter().map(|column| &column.folder).eq(&wanted) {
            return;
        }
        let mut old = std::mem::take(&mut self.parents.columns);
        self.parents.job = (!wanted.is_empty()).then(|| Job::start(events::VIEW_COLUMNS));
        for folder in wanted {
            let known = old.iter().position(|column| column.folder == folder).map(|at| old.swap_remove(at));
            let column = known.unwrap_or_else(|| self.open_parent(folder, cx));
            self.parents.columns.push(column);
        }
        self.parents_here();
        cx.notify();
    }

    /// The settings or the order changed, so all of them are read again.
    pub(super) fn parents_again(&mut self, cx: &mut Context<Self>) {
        self.parents.columns.clear();
        self.parents_follow(cx);
    }

    fn open_parent(&mut self, folder: ItemPath, cx: &mut Context<Self>) -> Column {
        let look = Look { order: self.look.order, show: self.look.show, ..Look::default() };
        let opened = Backend::engine(cx).files.open(&Place::Folder(folder.clone()), look, None);
        let Ok((events, open)) = opened else {
            if let Some(job) = self.parents.job.take() {
                job.failed("busy");
            }
            return Column::new(folder, None, Task::ready(()));
        };
        let own = folder.clone();
        let reader = cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                // The pane may be closing.
                if this.update(cx, |this, cx| this.parent_event(&own, event, cx)).is_err() {
                    break;
                }
            }
        });
        Column::new(folder, Some(open), reader)
    }

    fn parent_event(&mut self, folder: &ItemPath, event: FolderEvent, cx: &mut Context<Self>) {
        match event {
            FolderEvent::Rows(rows) => {
                let Some(column) = self.parents.columns.iter_mut().find(|column| column.folder == *folder) else {
                    return;
                };
                column.rows = rows;
                self.parents_here();
            }
            // The column stays empty. The open folder says itself when it cannot be read.
            FolderEvent::Failed { code, .. } => {
                if let Some(job) = self.parents.job.take() {
                    job.failed(code);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    /// Ends the log job once all columns are here, and brings the open folders into view.
    fn parents_here(&mut self) {
        let next: Vec<_> = (0..self.parents.columns.len()).map(|at| self.name_right_of(at)).collect();
        for (column, next) in self.parents.columns.iter_mut().zip(next) {
            if column.is_new && !column.rows.is_loading && !column.rows.visible.is_empty() {
                column.is_new = false;
                let row =
                    column.rows.visible.iter().position(|&item| Some(&column.rows.items[item].name) == next.as_ref());
                if let Some(row) = row {
                    column.scroll.scroll_to_item(row, ScrollStrategy::Center);
                }
            }
        }
        if self.parents.columns.iter().all(|column| !column.is_new)
            && let Some(job) = self.parents.job.take()
        {
            job.done(Some(self.parents.columns.len() as u64));
        }
    }

    /// The name of the folder that is open in the next column.
    fn name_right_of(&self, at: usize) -> Option<String> {
        let next = match (self.parents.columns.get(at + 1), &self.place) {
            (Some(column), _) => &column.folder,
            (None, Place::Folder(folder)) => folder,
            _ => return None,
        };
        next.file_name().map(|name| name.to_string_lossy().into_owned())
    }

    /// Right goes into the folder that has the keyboard, and Left goes back to the column before.
    pub(super) fn key_in_columns(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.view_as != ViewAs::Columns || !matches!(key, "left" | "right") {
            return false;
        }
        let Place::Folder(folder) = &self.place else { return false };
        if key == "left" {
            // Like the click on the folder to the left, so it is selected there.
            if folder.parent().is_some() {
                self.ask(Command::Reveal(folder.clone()), window, cx);
            }
            return true;
        }
        let row = self.selection.focused_row(&self.rows.visible);
        let item = row.map(|row| self.rows.visible[row]).filter(|&item| self.is_folder(item));
        if let Some(folder) = item.and_then(|item| self.path(item)) {
            self.ask(Command::Go(Place::Folder(folder)), window, cx);
        }
        true
    }

    /// The columns with the list of the open folder at their end.
    pub(super) fn with_parents(&self, list: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if self.parents.columns.is_empty() {
            return list;
        }
        let columns: Vec<_> = (0..self.parents.columns.len()).map(|at| self.parent_column(at, cx)).collect();
        div().flex_1().min_h_0().flex().children(columns).child(list).into_any_element()
    }

    fn parent_column(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let column = &self.parents.columns[at];
        let name = column
            .folder
            .file_name()
            .map_or_else(|| column.folder.display().to_string(), |name| name.to_string_lossy().into_owned());
        let rows = uniform_list(
            ("parent-rows", at),
            column.rows.visible.len(),
            cx.processor(move |this, rows: std::ops::Range<usize>, _, cx| {
                let next = this.name_right_of(at);
                rows.filter_map(|row| this.parent_row(at, row, next.as_deref(), cx)).collect::<Vec<_>>()
            }),
        );
        div()
            .id(("parent", at))
            .role(Role::ListBox)
            .aria_label(name)
            .w(px(COLUMN))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(colors(cx).line)
            .child(rows.track_scroll(&column.scroll).size_full().px(px(self.edge())))
            .into_any_element()
    }

    fn parent_row(&self, at: usize, row: usize, next: Option<&str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let column = self.parents.columns.get(at)?;
        let item: &Item = &column.rows.items[*column.rows.visible.get(row)?];
        let (colors, kind, is_next) = (colors(cx), Kind::of(item), Some(item.name.as_str()) == next);
        let path = column.folder.join(&item.name);
        let go = if kind == Kind::Folder { Command::Go(Place::Folder(path)) } else { Command::Reveal(path) };
        let name = SharedString::new(item.shown_name(self.chosen.endings));
        let element = div()
            .id(("parent-row", row))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(is_next)
            .w_full()
            .h(px(self.row))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(11.))
            .cursor_pointer()
            .when(item.hidden, |row| row.opacity(0.55))
            .map(|row| if is_next { row.bg(colors.selected) } else { row.hover(|row| row.bg(colors.raised)) })
            .on_click(cx.listener(move |this, _, window, cx| this.ask(go.clone(), window, cx)))
            .child(kind_icon(kind, SMALL_ICON, cx))
            .child(div().min_w_0().truncate().text_ellipsis_middle().child(name));
        Some(element.into_any_element())
    }
}

impl Column {
    fn new(folder: ItemPath, open: Option<OpenFolder>, reader: Task<()>) -> Self {
        let is_new = open.is_some();
        let scroll = UniformListScrollHandle::new();
        Self { folder, rows: Rows::default(), scroll, is_new, _open: open, _reader: reader }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/files/parents_shown.rs"]
mod tests;
