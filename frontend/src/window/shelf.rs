//! The shelf at the lower edge: files from many folders, kept for a while to do one thing with all of them.

use backend_core::{
    actions::Needs,
    items::{Basket, Held, ItemPath},
    navigation::{Place, is_remote},
};
use backend_engine::drives::Found;
use gpui::{App, Context, FocusHandle, Global, Pixels, Point, Task, UniformListScrollHandle, Window};

use super::{MainWindow, pane::Pane, words::blocked};
use crate::{
    app::{Backend, FileWork},
    menus::{self, Menu, Row},
};

/// All windows share it, and it is empty again after the app has ended.
#[derive(Default)]
struct Kept(Basket);

impl Global for Kept {}

pub(super) fn kept(cx: &App) -> Option<&Basket> {
    cx.try_global::<Kept>().map(|kept| &kept.0).filter(|basket| !basket.all().is_empty())
}

fn change<T>(cx: &mut App, change: impl FnOnce(&mut Basket) -> T) -> T {
    let done = change(&mut cx.default_global::<Kept>().0);
    cx.refresh_windows();
    done
}

/// How this window shows it.
pub(super) struct Shelf {
    pub is_open: bool,
    pub focus: FocusHandle,
    pub scroll: UniformListScrollHandle,
    /// Where the button went down, and on which item. Moving on from there drags it, or all of them.
    pub press: Option<(Point<Pixels>, Option<ItemPath>)>,
    checking: Task<()>,
}

impl Shelf {
    pub fn new(cx: &App) -> Self {
        Self {
            is_open: false,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            press: None,
            checking: Task::ready(()),
        }
    }
}

/// What can be done with everything on the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShelfWork {
    Copy,
    Move,
    Clipboard,
    Paths,
    Delete,
}

impl MainWindow {
    /// Programs and Windows get these files later, so they must be on this PC.
    pub(super) fn put_on_shelf(&mut self, items: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        if items.iter().any(|item| is_remote(item)) {
            return self.tell(blocked(Needs::OnThisPc), window, cx);
        }
        change(cx, |basket| basket.add(items));
        self.check_shelf(cx);
    }

    pub(super) fn take_off_shelf(&mut self, items: &[ItemPath], window: &mut Window, cx: &mut Context<Self>) {
        change(cx, |basket| basket.remove(items));
        if kept(cx).is_none() {
            self.close_shelf(window, cx);
        }
    }

    pub(super) fn clear_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        change(cx, Basket::clear);
        self.close_shelf(window, cx);
    }

    pub(super) fn toggle_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf.is_open {
            return self.close_shelf(window, cx);
        }
        if kept(cx).is_none() {
            return self.tell("window.shelf.empty", window, cx);
        }
        self.shelf.is_open = true;
        self.shelf.focus.focus(window, cx);
        self.check_shelf(cx);
        cx.notify();
    }

    pub(super) fn close_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf.is_open {
            self.shelf.is_open = false;
            self.focus_pane(window, cx);
        }
        cx.notify();
    }

    /// Looks which of the items are still there.
    pub(super) fn check_shelf(&mut self, cx: &mut Context<Self>) {
        let Some(items) = kept(cx).map(Basket::paths) else { return };
        // Without a thread the marks stay as they are, and every work looks again anyway.
        let Ok(look) = Backend::engine(cx).drives.look(items) else { return };
        self.shelf.checking = cx.spawn(async move |_, cx| {
            let mut all = Vec::new();
            while let Some(found) = look.next().await {
                all.push(found);
            }
            cx.update(|cx| mark(&all, cx));
        });
    }

    /// Does one thing with everything that is still there, and says when something was not.
    pub(super) fn use_shelf(&mut self, work: ShelfWork, window: &mut Window, cx: &mut Context<Self>) {
        let Some(items) = kept(cx).map(Basket::paths) else { return };
        // The folder of now, also when the user goes on while we look.
        let to = self.shelf_target();
        let Ok(look) = Backend::engine(cx).drives.look(items) else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let mut all = Vec::new();
            while let Some(found) = look.next().await {
                all.push(found);
            }
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                mark(&all, cx);
                let count = all.len();
                let is_there = |(path, found)| (!matches!(found, Found::Gone { .. })).then_some(path);
                let items: Vec<ItemPath> = all.into_iter().filter_map(is_there).collect();
                if items.is_empty() {
                    return this.tell("window.shelf.none_left", window, cx);
                }
                if items.len() < count {
                    this.tell("window.shelf.skipped", window, cx);
                }
                match (work, to) {
                    (ShelfWork::Copy, Some(to)) => this.work(FileWork::Copy { items, to }, window, cx),
                    (ShelfWork::Move, Some(to)) => this.work(FileWork::Move { items, to }, window, cx),
                    (ShelfWork::Copy | ShelfWork::Move, None) => {}
                    (ShelfWork::Clipboard, _) => this.put_files_on_clipboard(items, false, window, cx),
                    (ShelfWork::Paths, _) => menus::copy_paths(&items, cx),
                    (ShelfWork::Delete, _) => this.work(FileWork::Delete { items, forever: false }, window, cx),
                }
            });
        })
        .detach();
    }

    /// The open folder, where "Copy here" goes.
    pub(super) fn shelf_target(&self) -> Option<ItemPath> {
        match self.current() {
            Some((_, Place::Folder(folder))) => Some(folder),
            _ => None,
        }
    }

    pub(super) fn shelf_menu(&self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let row = |icon, label, work: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = cx.weak_entity();
            Row::run(icon, label, move |window, cx| {
                // The window may be closing.
                let _ = this.update(cx, |this, cx| work(this, window, cx));
            })
        };
        let menu = Menu::new(vec![
            vec![
                row("copy", "window.shelf.clipboard", |this, window, cx| {
                    this.use_shelf(ShelfWork::Clipboard, window, cx);
                }),
                row("link", "window.shelf.paths", |this, window, cx| this.use_shelf(ShelfWork::Paths, window, cx)),
            ],
            vec![
                row("close", "window.shelf.clear", Self::clear_shelf),
                row("trash", "window.shelf.delete", |this, window, cx| {
                    this.use_shelf(ShelfWork::Delete, window, cx);
                })
                .danger(),
            ],
        ]);
        menus::open(menu, at, self.run.clone(), window, cx);
    }

    /// Files are held over the shelf, so the panes below it are not meant.
    pub(super) fn files_over_shelf(&self, cx: &mut Context<Self>) {
        for folder in self.panes.values().filter_map(Pane::shown_folder).cloned().collect::<Vec<_>>() {
            folder.update(cx, |folder, cx| folder.files_elsewhere(cx));
        }
    }
}

fn mark(found: &[(ItemPath, Found)], cx: &mut App) {
    change(cx, |basket| {
        for (path, found) in found {
            let held = match found {
                Found::Folder => Held::Folder,
                Found::File | Found::Packed => Held::File,
                Found::Gone { .. } => Held::Gone,
            };
            basket.found(path, held);
        }
    });
}

#[cfg(test)]
#[path = "../../tests/unit/window/shelf.rs"]
mod tests;
