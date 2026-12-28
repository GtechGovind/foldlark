//! The folder tree. It follows the open folder one level at a time, and only visible lines are drawn.
//!
//! While its section is folded it reads nothing.

use std::{collections::HashMap, ops::Range, path::Path};

use backend_core::{
    items::ItemPath,
    navigation::{Branch, BranchState, Place, Tree},
};
use backend_engine::drives::DriveState;
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Role, ScrollStrategy, StatefulInteractiveElement, Styled, Task, UniformListScrollHandle, Window,
    div, prelude::FluentBuilder, px, uniform_list,
};

use super::{
    rows::{menu_of, opens, right_click},
    sections::Section,
};
use crate::{
    app::Backend,
    menus::{self, Leaves, Tools},
    ui::{
        icons::{folder, icon},
        text::t,
        theme::colors,
    },
    window::{MainWindow, going::Step, words},
};

const LINE: f32 = 32.;
/// More lines than this scroll inside the tree, so that the other sections stay near.
const MOST_LINES: usize = 12;
/// A deeper folder moves this far to the right.
const STEP: f32 = 14.;
/// Deeper ones stay below each other, or no room would be left for names.
const MOST_STEPS: usize = 8;

pub struct TreeView {
    tree: Tree,
    /// The folder it still opens the way to.
    target: Option<ItemPath>,
    /// The last folder it went to, so that a branch the user closes stays closed.
    followed: Option<ItemPath>,
    reading: HashMap<ItemPath, Task<()>>,
    /// The line of the keyboard.
    chosen: Option<ItemPath>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl TreeView {
    pub fn new(cx: &mut Context<MainWindow>) -> Self {
        Self {
            tree: Tree::default(),
            target: None,
            followed: None,
            reading: HashMap::new(),
            chosen: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }

    #[cfg(test)]
    pub fn branches(&self) -> &[Branch] {
        self.tree.branches()
    }
}

impl MainWindow {
    fn has_tree(&self) -> bool {
        let sections = &self.sidebar.sections.0;
        sections.iter().any(|shown| shown.section == Section::Folders && !shown.is_folded && !shown.is_hidden)
    }

    /// Goes on to the open folder. Called whenever that, the drives or the sections change.
    pub(in crate::window) fn follow_tree(&mut self, cx: &mut Context<Self>) {
        if !self.has_tree() {
            // Opened again, it starts anew with what is on the disk then.
            let tree = &mut self.sidebar.tree;
            (tree.tree, tree.followed, tree.target) = (Tree::default(), None, None);
            return tree.reading.clear();
        }
        let ready = |state: &DriveState| matches!(state, DriveState::Ready(_));
        let drives = self.sidebar.drives.iter().filter(|drive| ready(&drive.state));
        let roots: Vec<ItemPath> = drives.map(|drive| drive.root.clone()).collect();
        let here = match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => Some(folder.clone()),
            _ => None,
        };
        let tree = &mut self.sidebar.tree;
        tree.tree.set_roots(&roots);
        // The drive of this folder may come later than others, or have been away for a moment.
        let is_missing = here.as_ref().is_some_and(|here| tree.tree.nearest(here).is_none());
        if tree.followed != here || is_missing {
            tree.followed.clone_from(&here);
            tree.target = here;
        }
        self.step_tree(cx);
    }

    /// Opens the next folder on the way.
    fn step_tree(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let tree = &mut self.sidebar.tree;
        let Some(target) = tree.target.clone() else { return };
        if let Some(next) = tree.tree.next_to(&target) {
            return self.open_branch(&next, cx);
        }
        // Its drive may still be on the way.
        let Some(at) = tree.tree.nearest(&target) else { return };
        tree.chosen = tree.tree.branches().get(at).map(|branch| branch.path.clone());
        tree.scroll.scroll_to_item(at, ScrollStrategy::Center);
        // A branch that is read now goes on by itself.
        if tree.reading.is_empty() {
            tree.target = None;
        }
    }

    fn open_branch(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.sidebar.tree.tree.open(path) {
            self.read_branch(path.to_owned(), cx);
        }
    }

    fn read_branch(&mut self, path: ItemPath, cx: &mut Context<Self>) {
        let engine = Backend::engine(cx);
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let Ok(load) = engine.drives.all_folders_in(path.clone(), show_hidden) else {
            return self.sidebar.tree.tree.close(&path);
        };
        let own = path.clone();
        let reading = cx.spawn(async move |this, cx| {
            // A folder that cannot be read has nothing to show here. Opening it tells the reason.
            let folders = load.next().await.and_then(Result::ok).unwrap_or_default();
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                let tree = &mut this.sidebar.tree;
                tree.tree.fill(&path, &folders);
                tree.reading.remove(&path);
                this.step_tree(cx);
            });
        });
        self.sidebar.tree.reading.insert(own, reading);
    }

    /// Reads all open branches again, after folders were made, renamed or deleted.
    pub(in crate::window) fn read_tree_again(&mut self, cx: &mut Context<Self>) {
        for path in self.sidebar.tree.tree.opened() {
            self.read_branch(path, cx);
        }
    }

    fn close_branch(&mut self, path: &Path, cx: &mut Context<Self>) {
        let tree = &mut self.sidebar.tree;
        tree.tree.close(path);
        tree.target = None;
        tree.reading.retain(|reading, _| !reading.starts_with(path));
        cx.notify();
    }

    pub(super) fn tree_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        let tree = &self.sidebar.tree;
        let count = tree.tree.branches().len();
        let lines = cx.processor(|this: &mut Self, range: Range<usize>, window, cx| {
            let has_keys = this.sidebar.tree.focus.is_focused(window);
            range.filter_map(|at| this.branch_row(at, has_keys, cx)).collect::<Vec<_>>()
        });
        div()
            .id("tree")
            .role(Role::Tree)
            .aria_label(t("window.section.folders"))
            .track_focus(&tree.focus)
            .on_key_down(cx.listener(Self::tree_key))
            .flex_none()
            .h(px(LINE * count.min(MOST_LINES) as f32))
            .child(uniform_list("tree-lines", count, lines).track_scroll(&tree.scroll).size_full())
            .into_any_element()
    }

    fn branch_row(&self, at: usize, has_keys: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tree = &self.sidebar.tree;
        let Branch { path, depth, state } = tree.tree.branches().get(at)?.clone();
        let colors = colors(cx);
        let place = Place::Folder(path.clone());
        let is_here = self.is_here(&place);
        let name = words::folder_name(&path, &self.sidebar.drives);
        let is_open = matches!(state, BranchState::Open | BranchState::Reading);
        let (arrow, own, pressed) = (path.clone(), path.clone(), path.clone());
        let toggle = div().id("toggle").flex_none().size(px(18.)).flex().items_center().justify_center().when(
            state != BranchState::Empty,
            |toggle| {
                let name = if is_open { "chevron-down" } else { "chevron-right" };
                toggle.child(icon(name, px(14.)).text_color(colors.muted)).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        if is_open {
                            this.close_branch(&arrow, cx)
                        } else {
                            this.open_branch(&arrow, cx)
                        }
                        cx.notify();
                    },
                ))
            },
        );
        let row = div()
            .id(("branch", at))
            .debug_selector(move || format!("branch-{at}"))
            .role(Role::TreeItem)
            .aria_label(name.clone())
            .aria_level(depth + 1)
            .aria_selected(is_here)
            .when(state != BranchState::Empty, |row| row.aria_expanded(is_open))
            .h(px(LINE))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(4. + STEP * depth.min(MOST_STEPS) as f32))
            .pr(px(8.))
            .rounded(px(10.))
            .border_2()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .font_weight(FontWeight(if is_here { 650. } else { 480. }))
            .map(|row| if is_here { row.bg(colors.selected) } else { row.hover(|row| row.bg(colors.raised)) })
            .when(has_keys && tree.chosen.as_ref() == Some(&path), |row| {
                row.border_color(colors.accent).aria_active_descendant()
            })
            .child(toggle)
            .child(folder(px(18.), cx))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| {
                    this.sidebar.tree.chosen = Some(pressed.clone());
                }),
            );
        let row = opens(row, place, cx);
        let drive = self.sidebar.drives.iter().find(|drive| drive.root == own).cloned();
        let menu = move |_: &MainWindow, cx: &mut Context<MainWindow>| match &drive {
            Some(drive) => menu_of(drive, cx),
            None => menus::drive_menu(&own, Leaves::Never, Tools::None),
        };
        Some(right_click(row, cx, menu).into_any_element())
    }

    /// The arrows go through the lines, open and close them. Enter goes to the folder.
    fn tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let tree = &mut self.sidebar.tree;
        let last = tree.tree.branches().len().saturating_sub(1);
        // The line may have moved, or be gone with a branch that was closed.
        let at = tree.chosen.as_ref().and_then(|chosen| tree.tree.nearest(chosen)).unwrap_or_default();
        let Some(Branch { path, state, .. }) = tree.tree.branches().get(at).cloned() else { return };
        let is_open = matches!(state, BranchState::Open | BranchState::Reading);
        let mut next = at;
        match event.keystroke.key.as_str() {
            "up" => next = at.saturating_sub(1),
            "down" => next = (at + 1).min(last),
            "home" => next = 0,
            "end" => next = last,
            "right" if state == BranchState::Closed => self.open_branch(&path, cx),
            "right" if state == BranchState::Open => next = (at + 1).min(last),
            "left" if is_open => self.close_branch(&path, cx),
            "left" => next = tree.tree.parent(at).unwrap_or(at),
            "enter" | "space" => self.go_to(Step::To(Place::Folder(path)), window, cx),
            _ => return,
        }
        let tree = &mut self.sidebar.tree;
        tree.chosen = tree.tree.branches().get(next).map(|branch| branch.path.clone());
        tree.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/sidebar/tree.rs"]
mod tests;
