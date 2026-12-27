//! The small menu of each item, from its button, a right-click or Shift+F10.

use std::rc::Rc;

use backend_core::{
    home::Never,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use gpui::{Context, Entity, SharedString, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use super::{AppCard, HomeView, Item, words};
use crate::{
    app::Command,
    ui::{
        controls::component_icon,
        text::{t, t_with},
    },
};

/// Whose menu it is.
#[derive(Clone)]
pub(super) enum Target {
    Item(Rc<Item>),
    App(Rc<AppCard>),
    /// The free room around them.
    Page,
}

impl Target {
    pub(super) fn fill(
        &self,
        view: &Entity<HomeView>,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let menu = match self {
            Self::Item(item) => fill_item(item, view, menu),
            Self::App(app) => fill_app(app, view, menu),
            Self::Page => menu.item(
                line(t("home.menu.refresh"), view, |view, _, cx| view.refresh(cx)).icon(component_icon("refresh")),
            ),
        };
        add_rules(view, menu, window, cx)
    }
}

/// Everything the user hid. Choosing one brings it back.
fn add_rules(view: &Entity<HomeView>, menu: PopupMenu, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let rules = view.read(cx).hidden.clone();
    if rules.is_empty() {
        return menu;
    }
    let view = view.clone();
    menu.separator().submenu(t("home.menu.hidden"), window, cx, move |menu, _, _| {
        rules.iter().fold(menu.scrollable(true), |menu, (rule, name)| {
            let rule = rule.clone();
            menu.item(line(name.clone(), &view, move |view, _, cx| view.suggest_again(&rule, cx)))
        })
    })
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
    let menu = menu.item(
        line(t("home.menu.open"), view, move |view, window, cx| view.open(&place, kind, window, cx))
            .icon(component_icon("open-out")),
    );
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
