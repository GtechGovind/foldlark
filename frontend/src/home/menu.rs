//! The menu of each item and of the page, from a right-click or Shift+F10.

use std::rc::Rc;

use backend_core::{
    home::Never,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::shelf::Download;
use gpui::{Context, Entity, KeyDownEvent, Pixels, Point, SharedString, WeakEntity, Window};

use super::{AppCard, HomeView, Item, downloads::filing, moment::Group, words};
use crate::{
    app::Command,
    menus::{self, Menu, Row},
    ui::text::t_with,
};

/// Whose menu it is.
#[derive(Clone)]
pub(super) enum Target {
    Item(Rc<Item>),
    App(Rc<AppCard>),
    Group(Rc<Group>),
    Download(Rc<Download>),
    /// The free room around them.
    Page,
}

/// Whether a key opens the menu of what has the keyboard.
pub(crate) fn opens_menu(event: &KeyDownEvent) -> bool {
    let key = &event.keystroke;
    key.key == "menu" || key.key == "f10" && key.modifiers.shift
}

impl Target {
    pub(super) fn open(
        &self,
        view: &Entity<HomeView>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let home = view.read(cx);
        let view = view.downgrade();
        let mut groups = match self {
            Self::Item(item) => of_item(item, &view),
            Self::App(app) => of_app(app, &view),
            Self::Group(group) => of_group(group, &view),
            Self::Download(download) => of_download(download, &view),
            Self::Page => vec![vec![row("refresh", "home.menu.refresh", &view, |view, _, cx| view.refresh(cx))]],
        };
        // Everything the user hid. Choosing one brings it back.
        let hidden = home.hidden.iter().map(|(rule, name)| {
            let rule = rule.clone();
            let back = row("undo", "home.menu.hidden", &view, move |view, _, cx| view.suggest_again(&rule, cx));
            Row { name: Some(name.clone()), icon: None, ..back }
        });
        let hidden = Menu::new(vec![hidden.collect()]);
        if !hidden.is_empty() {
            groups.push(vec![Row::sub("undo", "home.menu.hidden", hidden)]);
        }
        let run = home.run.clone();
        menus::open(Menu::new(groups), position, run, window, cx);
    }
}

fn row(
    icon: &'static str,
    label: &'static str,
    view: &WeakEntity<HomeView>,
    act: impl Fn(&mut HomeView, &mut Window, &mut Context<HomeView>) + 'static,
) -> Row {
    let view = view.clone();
    Row::run(icon, label, move |window, cx| {
        // The page may be closed while its menu fades out.
        let _ = view.update(cx, |view, cx| act(view, window, cx));
    })
}

fn never(label: &'static str, rule: Never, what: SharedString, view: &WeakEntity<HomeView>) -> Row {
    row("skip", label, view, move |view, _, cx| view.never_suggest(rule.clone(), what.clone(), cx))
}

fn why(detail: &'static str, view: &WeakEntity<HomeView>) -> Row {
    row("info", "home.menu.why", view, move |view, _, cx| view.say(detail, cx))
}

fn of_item(item: &Rc<Item>, view: &WeakEntity<HomeView>) -> Vec<Vec<Row>> {
    let (path, kind): (ItemPath, _) = (item.path.clone(), item.kind);
    let opened = path.clone();
    let open = row("window", "home.menu.open", view, move |view, window, cx| view.open(&opened, kind, window, cx));
    let also = match kind {
        ItemKind::Folder => Row::ask("tab", "home.menu.new_tab", Command::GoInNewTab(Place::Folder(path.clone()))),
        ItemKind::File => Row::ask("folder-open", "home.menu.reveal", Command::Reveal(path.clone())),
    };
    let pinned = path.clone();
    let pin = row("pin", "home.menu.pin", view, move |view, _, cx| {
        let saving = view.engine.pin(&pinned);
        view.watch_saving(saving, cx);
    });
    let mut rules = vec![why(item.detail, view)];
    if kind == ItemKind::Folder {
        rules.push(never("home.never.folder", Never::Folder(path), item.name.clone(), view));
        return vec![vec![open, also, pin], rules];
    }
    rules.push(never("home.never.file", Never::Item(path), item.name.clone(), view));
    if let Some(folder) = item.path.parent() {
        let name = words::name(folder);
        let label = t_with("home.never.parent", &name).into();
        let rule = never("home.never.parent", Never::Folder(folder.into()), name, view);
        rules.push(Row { name: Some(label), ..rule });
    }
    if let Some(ending) = item.path.extension() {
        let ending = ending.to_string_lossy().to_lowercase();
        let label = t_with("home.never.type", &ending).into();
        let rule = Never::FileType(ending);
        let name = words::hidden(&rule);
        rules.push(Row { name: Some(label), ..never("home.never.type", rule, name, view) });
    }
    vec![vec![open, also, pin], rules]
}

fn of_group(group: &Rc<Group>, view: &WeakEntity<HomeView>) -> Vec<Vec<Row>> {
    let all = group.clone();
    let open = row("window", "home.together.open", view, move |view, window, cx| view.open_group(&all, window, cx));
    let Some(folder) = group.project.clone() else { return vec![vec![open], vec![why("home.detail.together", view)]] };
    let place = Place::Folder(folder.clone());
    vec![
        vec![open, Row::ask("folder-open", "home.menu.open_folder", Command::Go(place))],
        vec![
            why("home.detail.project", view),
            never("home.never.folder", Never::Folder(folder), group.name.clone(), view),
        ],
    ]
}

fn of_download(download: &Rc<Download>, view: &WeakEntity<HomeView>) -> Vec<Vec<Row>> {
    let (path, opened) = (download.path.clone(), download.path.clone());
    let mut rows = vec![Row::ask("folder-open", "home.menu.reveal", Command::Reveal(path))];
    if !download.is_running {
        let open = move |view: &mut HomeView, window: &mut Window, cx: &mut Context<HomeView>| {
            view.open(&opened, ItemKind::File, window, cx);
        };
        rows.insert(0, row("window", "home.menu.open", view, open));
    }
    if let Some(name) = filing(download) {
        let filed = download.clone();
        let file_away =
            row("move", "home.download.move", view, move |view, window, cx| view.file_away(&filed, window, cx));
        rows.push(Row { name: Some(name), ..file_away });
    }
    vec![rows]
}

fn of_app(app: &Rc<AppCard>, view: &WeakEntity<HomeView>) -> Vec<Vec<Row>> {
    vec![
        vec![Row::ask("window", "home.menu.start", Command::StartApp(app.id.clone()))],
        vec![why(app.detail, view), never("home.never.app", Never::App(app.id.clone()), app.name.clone(), view)],
    ]
}
