//! The column with checksums. It fills in the background: first what is on screen, then the rest of the folder.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    time::{Duration, SystemTime},
};

use backend_core::{items::ItemKind, settings::ColumnId};
use backend_engine::files::Rows;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, div, px,
};
use gpui_component::tooltip::Tooltip;

use crate::{
    app::Backend,
    files::{FolderView, draw::pictures::picture_key},
    ui::text::t,
};

/// Enough to tell files apart at a glance. All of it is at the pointer and in the properties.
const SHOWN: usize = 12;
/// Scrolling asks at most this often.
const WAIT: Duration = Duration::from_millis(80);

/// A checksum, with the size and date the file had. An error is a file that could not be read.
type Known = (u64, Option<SystemTime>, Result<SharedString, ()>);

#[derive(Default)]
pub struct Sums {
    /// By [`picture_key`], because names repeat in the folders inside.
    known: HashMap<u64, Known>,
    /// What was asked for first. Scrolling to others puts those first instead.
    first: HashSet<u64>,
    /// Everything was asked for since the rows changed.
    is_asked: bool,
    /// Dropping it stops the work.
    reader: Option<Task<()>>,
}

impl Sums {
    /// Another folder has other files.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The items may have changed. What runs now is finished first, so that a large file gets done in a busy folder.
    pub fn rows_changed(&mut self) {
        self.is_asked = false;
    }

    fn of(&self, rows: &Rows, at: usize) -> Option<&Result<SharedString, ()>> {
        let item = &rows.items[at];
        let (size, modified, sum) = self.known.get(&picture_key(rows, at))?;
        (*size == item.size && *modified == item.modified).then_some(sum)
    }

    fn needs(&self, rows: &Rows, at: usize) -> bool {
        let item = &rows.items[at];
        // Reading a file that is only in the cloud would download it.
        item.kind == ItemKind::File && !item.cloud_only && self.of(rows, at).is_none()
    }
}

impl FolderView {
    /// Call it with the rows of every frame.
    pub(in crate::files) fn work_out_sums(&mut self, on_screen: Range<usize>, cx: &mut Context<Self>) {
        if self.column_width(&ColumnId::Checksum).is_none() {
            // Nobody sees them, so nothing is read.
            self.sums.reader = None;
            return self.sums.rows_changed();
        }
        let visible = &self.rows.visible;
        let front = visible.get(on_screen).unwrap_or_default();
        let missing = |item: &&usize| self.sums.needs(&self.rows, **item);
        let is_new = |item: &usize| !self.sums.first.contains(&picture_key(&self.rows, *item));
        let is_busy = self.sums.is_asked || self.sums.reader.is_some();
        if is_busy && !front.iter().filter(missing).any(is_new) {
            return;
        }
        let front: Vec<usize> = front.iter().filter(missing).copied().collect();
        let first = front.iter().map(|item| picture_key(&self.rows, *item)).collect();
        let in_front: HashSet<usize> = front.iter().copied().collect();
        let rest = visible.iter().filter(missing).copied().filter(|item| !in_front.contains(item));
        let wanted: Vec<usize> = front.into_iter().chain(rest).collect();
        let files: Vec<_> = wanted.iter().filter_map(|item| Some((*item, self.path(*item)?))).collect();
        (self.sums.first, self.sums.is_asked) = (first, true);
        if files.is_empty() {
            return;
        }
        // The items can move while the files are read.
        let read = |at: &usize| (*at, (picture_key(&self.rows, *at), &self.rows.items[*at]));
        let read = wanted.iter().map(read).map(|(at, (key, item))| (at, (key, item.size, item.modified)));
        let read: HashMap<usize, (u64, u64, Option<SystemTime>)> = read.collect();
        let inspect = Backend::engine(cx).inspect;
        self.sums.reader = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT).await;
            // Without a thread the column stays empty until the next scroll.
            let working = inspect.checksums(files).ok();
            while let Some((at, sum)) = async { working.as_ref()?.next().await }.await {
                let Some(&(key, size, modified)) = read.get(&at) else { continue };
                let kept = this.update(cx, |this, cx| {
                    this.sums.known.insert(key, (size, modified, sum.map(SharedString::from).map_err(drop)));
                    cx.notify();
                });
                // The pane is closed.
                if kept.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.sums.reader = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn sum(&self, position: usize, width: f32) -> AnyElement {
        let item = &self.rows.items[position];
        let cell = div().id(("sum", position)).w(px(width)).flex_none().truncate().text_size(px(self.text - 1.));
        match self.sums.of(&self.rows, position) {
            _ if item.kind == ItemKind::Folder => cell.into_any_element(),
            _ if item.cloud_only => cell.child(t("files.checksum.online")).into_any_element(),
            None => cell.child(t("files.checksum.waiting")).into_any_element(),
            Some(Err(())) => cell.child(t("files.checksum.failed")).into_any_element(),
            Some(Ok(sum)) => {
                let full = sum.clone();
                cell.role(Role::Label)
                    .aria_label(full.clone())
                    .font_weight(FontWeight(500.))
                    .child(SharedString::new(&sum[..SHOWN.min(sum.len())]))
                    .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    .into_any_element()
            }
        }
    }

    /// The checksums on screen and of the rest, as they are drawn, once they are known.
    pub(super) fn known_sums(&self) -> impl Iterator<Item = String> {
        let known = self.rows.visible.iter().filter_map(|&at| self.sums.of(&self.rows, at)?.as_ref().ok());
        known.map(|sum| sum.chars().take(SHOWN).collect())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/sums.rs"]
mod tests;
