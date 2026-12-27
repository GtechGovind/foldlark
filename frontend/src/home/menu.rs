//! The small menu of each item, from its button, a right-click or Shift+F10.

use std::rc::Rc;

use backend_core::{
    home::Never,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::home::Pin;
use gpui::{App, Context, Entity, SharedString, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use super::{AppCard, HomeView, Item, words};
use crate::{
    app::Command,
    ui::text::{t, t_with},
};

/// Whose menu it is.
#[derive(Clone)]
pub(super) enum Target {
    Item(Rc<Item>),
    App(Rc<AppCard>),
    /// A pin and its place in the list.
    Pin(Rc<Pin>, usize),
}

impl Target {
    pub(super) fn name(&self) -> SharedString {
        match self {
            Self::Item(item) => item.name.clone(),
            Self::App(app) => app.name.clone(),
            Self::Pin(pin, _) => words::name(&pin.path),
        }
    }

    pub(super) fn fill(&self, view: &Entity<HomeView>, menu: PopupMenu, cx: &App) -> PopupMenu {
        match self {
            Self::Item(item) => fill_item(item, view, menu),
            Self::App(app) => fill_app(app, view, menu),
            Self::Pin(pin, place) => fill_pin(pin, *place, view.read(cx).pins.len(), view, menu),
        }
    }
}

/// One line of the menu. `label` is ready to read.
fn line(
    label: impl Into<SharedString>,
    view: &Entity<HomeView>,
    act: impl Fn(&mut HomeView, &mut Window, &mut Context<HomeView>) + 'static,
) -> PopupMenuItem {
    let view = view.downgrade();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        // The page may be closed while its menu fades out.
        let _ = view.update(cx, |view, cx| act(view, window, cx));
    })
}

fn open_lines(path: &ItemPath, kind: ItemKind, view: &Entity<HomeView>, menu: PopupMenu) -> PopupMenu {
    let place = path.clone();
    let menu = menu.item(line(t("home.menu.open"), view, move |view, window, cx| view.open(&place, kind, window, cx)));
    let place = path.clone();
    match kind {
        ItemKind::Folder => menu.item(line(t("home.menu.new_tab"), view, move |view, window, cx| {
            view.send(Command::GoInNewTab(Place::Folder(place.clone())), window, cx);
        })),
        ItemKind::File => menu.item(line(t("home.menu.reveal"), view, move |view, window, cx| {
            view.send(Command::Reveal(place.clone()), window, cx);
        })),
    }
}

fn never(label: impl Into<SharedString>, rule: Never, what: SharedString, view: &Entity<HomeView>) -> PopupMenuItem {
    line(label, view, move |view, _, cx| view.never_suggest(rule.clone(), what.clone(), cx))
}

fn why(detail: &'static str, view: &Entity<HomeView>) -> PopupMenuItem {
    line(t("home.menu.why"), view, move |view, _, cx| view.say(detail, cx))
}

fn fill_item(item: &Rc<Item>, view: &Entity<HomeView>, menu: PopupMenu) -> PopupMenu {
    let path = item.path.clone();
    let menu = open_lines(&item.path, item.kind, view, menu)
        .item(line(t("home.menu.pin"), view, move |view, _, cx| {
            let saving = view.engine.pin(&path);
            view.watch_saving(saving, cx);
        }))
        .separator()
        .item(why(item.detail, view));
    let (path, name) = (item.path.clone(), item.name.clone());
    if item.kind == ItemKind::Folder {
        return menu.item(never(t("home.never.folder"), Never::Folder(path), name, view));
    }
    let mut menu = menu.item(never(t("home.never.file"), Never::Item(path), name, view));
    if let Some(folder) = item.path.parent() {
        let name = words::name(folder);
        let label = t_with("home.never.parent", &name);
        menu = menu.item(never(label, Never::Folder(folder.into()), name, view));
    }
    if let Some(ending) = item.path.extension() {
        let rule = Never::FileType(ending.to_string_lossy().to_lowercase());
        let name = words::hidden(&rule);
        menu = menu.item(never(t_with("home.never.type", ending.to_string_lossy().to_lowercase()), rule, name, view));
    }
    menu
}

fn fill_app(app: &Rc<AppCard>, view: &Entity<HomeView>, menu: PopupMenu) -> PopupMenu {
    let id = app.id.clone();
    menu.item(line(t("home.menu.start"), view, move |view, window, cx| {
        view.send(Command::StartApp(id.clone()), window, cx);
    }))
    .separator()
    .item(why(app.detail, view))
    .item(never(t("home.never.app"), Never::App(app.id.clone()), app.name.clone(), view))
}

/// Moving lines are the keyboard's way to do what dragging does.
fn fill_pin(pin: &Rc<Pin>, place: usize, count: usize, view: &Entity<HomeView>, menu: PopupMenu) -> PopupMenu {
    let move_to = |key, to: usize| {
        let path = pin.path.clone();
        line(t(key), view, move |view, _, cx| view.move_pin(&path, to, cx))
    };
    let mut menu = open_lines(&pin.path, pin.kind, view, menu).separator();
    if place > 0 {
        menu = menu.item(move_to("home.menu.up", place - 1));
    }
    if place + 1 < count {
        menu = menu.item(move_to("home.menu.down", place + 1));
    }
    let path = pin.path.clone();
    menu.item(line(t("home.menu.unpin"), view, move |view, _, cx| {
        let saving = view.engine.unpin(&path);
        view.watch_saving(saving, cx);
    }))
}
