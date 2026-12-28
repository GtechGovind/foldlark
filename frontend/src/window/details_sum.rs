//! What a folder or many selected items hold together, for the panel beside the files.

use std::time::Duration;

use backend_core::items::{ItemKind, ItemPath};
use backend_engine::sums::{Added, Sum};
use gpui::{Context, Entity, Task};

use super::MainWindow;
use crate::{
    app::Backend,
    files::FolderView,
    ui::text::{number, size, t, t_with},
};

/// Reading many folders starts only when the selection rests.
const REST: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Together {
    /// Which selection, by its sign.
    of: Option<u64>,
    pub(super) added: Added,
    /// Dropping it stops the adding.
    _job: Option<Task<()>>,
}

impl MainWindow {
    /// Adds up a folder or several items when others are selected. `None` when the panel is closed.
    pub(super) fn sum_follow(&mut self, folder: Option<&Entity<FolderView>>, cx: &mut Context<Self>) {
        let folder = folder.map(|folder| folder.read(cx)).filter(|folder| match folder.facts().selected {
            0 => false,
            1 => folder.only_selected().is_some_and(|(_, item)| item.kind == ItemKind::Folder),
            _ => true,
        });
        let sign = folder.map(|folder| folder.facts().selected_sign);
        if sign == self.together.of {
            return;
        }
        let items: Vec<ItemPath> = folder.map(FolderView::selected).unwrap_or_default();
        self.together = Together { of: sign, ..Together::default() };
        if items.is_empty() {
            return;
        }
        self.together._job = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            // Without a thread the panel shows only the number of items.
            let Ok(Ok(adding)) = this.update(cx, |_, cx| Backend::engine(cx).files.sum_up(items)) else { return };
            while let Some(added) = adding.next().await {
                let shown = this.update(cx, |this, cx| {
                    this.together.added = added;
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        }));
    }
}

/// The lines about a sum, each with its label. Nothing before there is a first number.
/// `is_inside` is for one folder, which does not hold itself.
pub fn lines(added: &Added, is_inside: bool) -> Vec<(&'static str, String)> {
    let Sum { files, folders, size: bytes, on_disk, unread } = added.sum;
    if *added == Added::default() {
        return Vec::new();
    }
    let words = |text: String| if added.is_done { text } else { t_with("window.details.so_far", text) };
    let count = |many: u64, one: &'static str, more: &'static str| match many {
        0 => None,
        1 => Some(t(one).to_string()),
        _ => Some(t_with(more, number(many as usize))),
    };
    let holds = [
        count(files, "window.details.file", "window.details.files"),
        count(folders.saturating_sub(is_inside.into()), "window.details.folder", "window.details.folders"),
    ];
    let holds: Vec<_> = holds.into_iter().flatten().collect();
    let mut lines = vec![
        ("window.details.size", words(size(bytes))),
        ("window.details.on_disk", words(size(on_disk))),
        ("window.details.holds", holds.join(", ")),
    ];
    if unread > 0 {
        lines.push(("window.details.unread", number(unread as usize)));
    }
    lines
}

#[cfg(test)]
#[path = "../../tests/unit/window/details_sum.rs"]
mod tests;
