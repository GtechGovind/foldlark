//! The line at the bottom: how many items, what is selected, running work and free space.

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::drives::Space;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, Task, Window,
    div, px,
};

use super::MainWindow;
use crate::{
    app::Backend,
    files::FolderFacts,
    ui::{
        text::{number, size, t, t_with},
        theme::colors,
    },
};

/// The free space where the active folder is.
#[derive(Default)]
pub struct FreeSpace {
    folder: Option<ItemPath>,
    space: Option<Space>,
    _read: Option<Task<()>>,
}

impl MainWindow {
    /// Asks for the free space again. The old number stays until the answer comes.
    pub(super) fn read_free_space(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let folder = match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => folder.clone(),
            _ => {
                self.free = FreeSpace::default();
                return;
            }
        };
        if self.free.folder.as_ref().is_none_or(|old| old.components().next() != folder.components().next()) {
            self.free.space = None;
        }
        self.free.folder = Some(folder.clone());
        // Without a thread the status bar leaves it out.
        self.free._read = Backend::engine(cx).drives.space(folder).ok().map(|read| {
            cx.spawn(async move |this, cx| {
                let space = read.next().await;
                // The window may be closed by now.
                let _ = this.update(cx, |this, cx| {
                    this.free.space = space;
                    cx.notify();
                });
            })
        });
    }

    pub(super) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let pane = self.active_pane();
        let facts = pane.filter(|pane| pane.shown_folder().is_some()).map(|pane| pane.facts(cx));
        let left = facts.map(folder_texts).unwrap_or_default();
        let right = [
            count("window.jobs.one", "window.jobs.many", self.transfers.read(cx).running()),
            self.free.space.map(|space| t_with("window.free", size(space.free))),
        ];
        let right: Vec<String> = right.into_iter().flatten().collect();
        let texts: Vec<&str> = left.iter().chain(&right).map(String::as_str).collect();
        let spoken = if texts.is_empty() { t("window.status").into() } else { texts.join(", ") };
        div()
            .id("status")
            .role(Role::Status)
            // A screen reader hears only names, not the texts inside.
            .aria_label(spoken)
            .h(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(18.))
            .px(px(14.))
            .overflow_hidden()
            .whitespace_nowrap()
            .bg(colors.panel)
            .border_t_1()
            .border_color(colors.line)
            .text_size(px(12.5))
            .text_color(colors.muted)
            .children(left)
            .child(div().flex_1())
            .children(right)
    }
}

/// Such as "14 items", "2 hidden by the filter" and "1 selected, 1.9 MB".
fn folder_texts(facts: FolderFacts) -> Vec<String> {
    if facts.is_loading && facts.shown == 0 {
        return vec![t("window.loading").into()];
    }
    let shown = if facts.shown == 0 {
        Some(t("window.items.none").into())
    } else {
        count("window.items.one", "window.items.many", facts.shown)
    };
    let selected = (facts.selected > 0).then(|| {
        let selected = t_with("window.selected", number(facts.selected));
        // Folders have no size here, so nothing is better than "0 bytes".
        if facts.selected_size > 0 { format!("{selected}, {}", size(facts.selected_size)) } else { selected }
    });
    let filtered = facts.is_filtered.then(|| t_with("window.filtered", number(facts.filtered_out)));
    [shown, filtered, selected].into_iter().flatten().collect()
}

/// A number with the right word for one or many. `None` for zero.
fn count(one: &'static str, many: &'static str, number_of: usize) -> Option<String> {
    match number_of {
        0 => None,
        1 => Some(t(one).into()),
        _ => Some(t_with(many, number(number_of))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_speaks_plainly() {
        let facts = FolderFacts { shown: 1, ..Default::default() };
        assert_eq!(folder_texts(facts), ["1 item"]);
        let facts = FolderFacts {
            shown: 14_000,
            filtered_out: 2,
            is_filtered: true,
            selected: 3,
            selected_size: 2048,
            is_loading: false,
        };
        assert_eq!(folder_texts(facts), ["14,000 items", "2 hidden by the filter", "3 selected, 2.0 KB"]);
        assert_eq!(folder_texts(FolderFacts::default()), ["No items"]);
        assert_eq!(folder_texts(FolderFacts { is_loading: true, ..Default::default() }), ["Loading\u{2026}"]);
        assert_eq!(folder_texts(FolderFacts { selected: 1, shown: 1, ..Default::default() }), ["1 item", "1 selected"]);
        assert_eq!(count("window.jobs.one", "window.jobs.many", 0), None);
        assert_eq!(count("window.jobs.one", "window.jobs.many", 1).as_deref(), Some("1 job running"));
    }
}
