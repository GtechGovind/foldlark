//! The columns of add-ons. Only what is on the screen is asked for, and the folder never waits for an answer.

use std::{collections::HashMap, ops::Range, time::Duration};

use backend_core::{
    items::ItemKind,
    navigation::{Place, is_remote},
    settings::ViewAs,
};
use backend_engine::files::Rows;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, div, px,
};
use gpui_component::tooltip::Tooltip;

use crate::{
    app::Backend,
    files::{
        FolderView,
        draw::{columns::NARROWEST_NAME, pictures::picture_key},
        sizes::GAP,
    },
};

const WIDTH: f32 = 96.;
/// Scrolling asks at most this often.
const WAIT: Duration = Duration::from_millis(80);

/// A column that this folder shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Added {
    add_on: String,
    version: String,
    id: String,
    title: SharedString,
    /// The title with the name of the add-on, for screen readers and at the pointer.
    full: SharedString,
}

/// What a file has in a column, with the size and date it had then. Nothing also stands for "no answer".
type Cell = (u64, Option<std::time::SystemTime>, Option<SharedString>);

#[derive(Default)]
pub struct AddedColumns {
    /// Those that are for any file here.
    columns: Vec<Added>,
    /// `columns` is about the rows and add-ons of now.
    is_known: bool,
    /// One for each column, by [`picture_key`], because names repeat in the folders inside.
    cells: Vec<HashMap<u64, Cell>>,
    /// Dropping it stops the question.
    reader: Option<Task<()>>,
}

impl AddedColumns {
    /// Another folder has other files.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Other files may be here, or another add-on.
    pub fn rows_changed(&mut self) {
        self.is_known = false;
    }

    fn cell(&self, column: usize, rows: &Rows, at: usize) -> Option<&Option<SharedString>> {
        let item = &rows.items[at];
        let (size, modified, text) = self.cells.get(column)?.get(&picture_key(rows, at))?;
        (*size == item.size && *modified == item.modified).then_some(text)
    }
}

impl FolderView {
    /// How many columns there is room for. None in a split, among icons, and where files are not on this PC's disks.
    fn added_count(&self) -> usize {
        let is_on_disk =
            matches!(&self.place, Place::Folder(folder) if !is_remote(folder)) && self.rows.archive.is_none();
        if self.view_as != ViewAs::Rows || self.is_split || !is_on_disk {
            return 0;
        }
        let room = ((self.left_by_columns() - NARROWEST_NAME) / (WIDTH + GAP)).max(0.) as usize;
        self.added.columns.len().min(room)
    }

    /// With the gaps.
    pub(super) fn added_width(&self) -> f32 {
        self.added_count() as f32 * (WIDTH + GAP)
    }

    /// Finds those that are for a file in this folder. Call it before the names of the columns are drawn.
    pub(in crate::files) fn find_added(&mut self) {
        if std::mem::replace(&mut self.added.is_known, true) {
            return;
        }
        let files = || {
            let items = self.rows.visible.iter().map(|item| &self.rows.items[*item]);
            items.filter(|item| item.kind == ItemKind::File)
        };
        let mut found = Vec::new();
        for add_on in self.seen.extensions_on() {
            for column in &add_on.columns {
                if files().any(|item| column.is_for(&item.name)) {
                    found.push(Added {
                        add_on: add_on.id.clone(),
                        version: add_on.version.clone(),
                        id: column.id.clone(),
                        title: column.name.clone().into(),
                        full: format!("{} ({})", column.name, add_on.name).into(),
                    });
                }
            }
        }
        // What is known stays with its column.
        let old = std::mem::take(&mut self.added.columns);
        let mut cells = std::mem::take(&mut self.added.cells);
        self.added.cells = found
            .iter()
            .map(|new| old.iter().position(|old| old == new).map(|at| std::mem::take(&mut cells[at])))
            .map(Option::unwrap_or_default)
            .collect();
        self.added.columns = found;
    }

    /// Call it with the rows of every frame.
    pub(in crate::files) fn fill_added(&mut self, on_screen: Range<usize>, cx: &mut Context<Self>) {
        if self.added.reader.is_some() {
            return;
        }
        let rows = self.rows.visible.get(on_screen).unwrap_or_default();
        let next = (0..self.added_count()).find_map(|at| {
            let column = self.added.columns.get(at)?;
            let manifest = self.seen.extensions_on().find(|add_on| add_on.id == column.add_on)?;
            let own = manifest.columns.iter().find(|own| own.id == column.id)?;
            let missing: Vec<usize> = rows
                .iter()
                .copied()
                .filter(|position| {
                    let item = &self.rows.items[*position];
                    item.kind == ItemKind::File
                        && own.is_for(&item.name)
                        && self.added.cell(at, &self.rows, *position).is_none()
                })
                .collect();
            (!missing.is_empty()).then(|| (at, column.clone(), missing))
        });
        let Some((at, column, missing)) = next else { return };
        // The items can move while the add-on works.
        let known = |at: &usize| {
            let item = &self.rows.items[*at];
            (picture_key(&self.rows, *at), item.size, item.modified)
        };
        let wanted: Vec<_> = missing.iter().filter_map(|item| Some((known(item), self.path(*item)?))).collect();
        let (keys, files): (Vec<_>, Vec<_>) = wanted.into_iter().unzip();
        let extensions = Backend::engine(cx).extensions;
        self.added.reader = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT).await;
            let count = keys.len();
            let answer = match extensions.column(column.add_on.clone(), column.id.clone(), files) {
                Ok(job) => job.next().await,
                Err(_) => None,
            };
            // A failure leaves the cells empty. They are not asked for again until the files change.
            let texts = answer.and_then(Result::ok).unwrap_or_else(|| vec![None; count]);
            // The pane may be closed.
            let _ = this.update(cx, |this, cx| {
                this.added.reader = None;
                // The columns may be others by now.
                if this.added.columns.get(at) == Some(&column) {
                    for ((key, size, modified), text) in keys.into_iter().zip(texts) {
                        this.added.cells[at].insert(key, (size, modified, text.map(SharedString::from)));
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::files) fn added_titles(&self) -> Vec<AnyElement> {
        let columns = self.added.columns.iter().take(self.added_count());
        columns
            .enumerate()
            .map(|(at, column)| {
                let full = column.full.clone();
                div()
                    .id(("added", at))
                    .debug_selector(move || format!("added-{at}"))
                    .role(Role::ColumnHeader)
                    .aria_label(full.clone())
                    .w(px(WIDTH))
                    .flex_none()
                    .truncate()
                    .child(column.title.clone())
                    .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect()
    }

    pub(in crate::files) fn added_cells(&self, position: usize) -> Vec<AnyElement> {
        (0..self.added_count())
            .map(|at| {
                let cell = div().w(px(WIDTH)).flex_none().truncate().text_size(px(self.text));
                let Some(Some(text)) = self.added.cell(at, &self.rows, position) else {
                    return cell.into_any_element();
                };
                let full = text.clone();
                cell.id(SharedString::from(format!("added-{at}-{position}")))
                    .role(Role::Label)
                    .aria_label(full.clone())
                    .child(text.clone())
                    .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/added.rs"]
mod tests;
