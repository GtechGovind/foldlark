//! The column with checksums. It fills in the background: first what is on screen, then the rest of the folder.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    time::{Duration, SystemTime},
};

use backend_core::{
    items::ItemKind,
    navigation::{Place, is_remote},
    settings::ViewAs,
};
use backend_engine::files::Rows;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, div, px,
};
use gpui_component::tooltip::Tooltip;

use crate::{
    app::Backend,
    files::{
        FolderView,
        draw::{header::NARROWEST_NAME, pictures::picture_key},
        sizes::GAP,
    },
    ui::text::t,
};

const WIDTH: f32 = 130.;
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
    /// `None` when it is off, when names would get too little room, and where files are not on this PC's disks.
    pub(in crate::files) fn sum_width(&self) -> Option<f32> {
        let is_on_disk =
            matches!(&self.place, Place::Folder(folder) if !is_remote(folder)) && self.rows.archive.is_none();
        let is_on = self.chosen.checksums && self.view_as == ViewAs::Rows && is_on_disk;
        (is_on && self.left_by_columns() - WIDTH - GAP >= NARROWEST_NAME).then_some(WIDTH)
    }

    /// Call it with the rows of every frame.
    pub(in crate::files) fn work_out_sums(&mut self, on_screen: Range<usize>, cx: &mut Context<Self>) {
        if self.sum_width().is_none() {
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

    pub(in crate::files) fn sum_title(&self) -> Option<impl IntoElement + use<>> {
        let width = self.sum_width()?;
        let title = t("files.column.checksum");
        Some(div().id("checksum").role(Role::ColumnHeader).aria_label(title).w(px(width)).flex_none().child(title))
    }

    pub(in crate::files) fn sum(&self, position: usize) -> Option<AnyElement> {
        let width = self.sum_width()?;
        let item = &self.rows.items[position];
        let cell = div().id(("sum", position)).w(px(width)).flex_none().truncate().text_size(px(self.text - 1.));
        Some(match self.sums.of(&self.rows, position) {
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
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/sums.rs"]
mod tests;
