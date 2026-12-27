//! Where the menu lives in the window: opens it, fills in what comes later, and closes it.

use std::{collections::HashMap, io, time::Duration};

use backend_core::{actions::Situation, items::ItemPath, navigation::Place};
use backend_engine::{
    Running,
    shell::{App as OtherApp, Offer},
};
use gpui::{
    App, Context, DismissEvent, Entity, FocusHandle, Focusable, FutureExt, Global, IntoElement, ParentElement, Pixels,
    Point, Render, Subscription, Task, WeakEntity, Window, WindowId, anchored, deferred, div, px,
};
use gpui_component::menu::PopupMenu;

use super::{
    draw::{Apps, add_apps, add_rows},
    problem,
    rows::{Choice, Kind, Row, rows},
};
use crate::app::{Backend, Command, Run};

/// How long the menu waits to know whether an item is a folder. Normally that takes a few
/// milliseconds. The whole menu must be there after 50, also when a network folder does not answer.
const PATIENCE: Duration = Duration::from_millis(30);
/// Space that stays free between the menu and the edge of the window.
const EDGE: Pixels = px(8.);

/// The layer above everything else in the window. At most one menu is open.
#[derive(Default)]
pub struct MenuLayer {
    open: Option<Open>,
    /// Asks Windows about the item. A newer menu replaces it, and with it the old answers.
    looking: Option<Task<()>>,
}

struct Open {
    menu: Entity<PopupMenu>,
    position: Point<Pixels>,
    /// What had the keyboard before. It gets it back.
    before: Option<FocusHandle>,
    _closed: Subscription,
}

pub struct Request {
    pub items: Vec<ItemPath>,
    pub place: Place,
    pub now: Situation,
    pub position: Point<Pixels>,
    pub run: Run,
}

/// The layer of each window, so that a screen can open a menu without knowing the window's parts.
#[derive(Default)]
struct Layers(HashMap<WindowId, WeakEntity<MenuLayer>>);

impl Global for Layers {}

/// The place for menus. The window draws it as its last child.
pub fn layer(window: &mut Window, cx: &mut App) -> Entity<MenuLayer> {
    window.use_keyed_state("menus", cx, |window, cx| {
        let this = cx.weak_entity();
        let layers = &mut cx.default_global::<Layers>().0;
        layers.retain(|_, layer| layer.upgrade().is_some());
        layers.insert(window.window_handle().window_id(), this);
        MenuLayer::default()
    })
}

/// Runs `work` with the layer of this window, if the window has drawn one.
pub fn with(
    window: &mut Window,
    cx: &mut App,
    work: impl FnOnce(&mut MenuLayer, &mut Window, &mut Context<MenuLayer>),
) {
    let id = window.window_handle().window_id();
    let layer = cx.default_global::<Layers>().0.get(&id).and_then(WeakEntity::upgrade);
    if let Some(layer) = layer {
        layer.update(cx, |layer, cx| work(layer, window, cx));
    }
}

impl MenuLayer {
    /// Opens the menu, at the latest after [`PATIENCE`].
    pub fn show(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let one = match (&request.items[..], &request.place) {
            ([item], Place::Folder(_) | Place::Home) => Some(item.clone()),
            _ => None,
        };
        // When no thread can start, the menu opens with what is known.
        let offers = one.and_then(|item| Some((Backend::engine(cx).shell.offers(item.clone()).ok()?, item)));
        let Some((offers, item)) = offers else {
            let rows = rows(&request.items, &request.place, &request.now, None);
            return self.open(rows, request.position, None, &request.run, window, cx);
        };
        self.show_one(request, item, offers, window, cx);
    }

    /// Opens the menu of one item as soon as its kind is known, and fills in the apps later.
    pub fn show_one(
        &mut self,
        request: Request,
        item: ItemPath,
        offers: Running<Offer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The old menu may be closing just now. Its end must not stop this one.
        self.put_away(window, cx);
        self.looking = Some(cx.spawn_in(window, async move |layer, cx| {
            let first = offers.next().with_timeout(PATIENCE, cx.background_executor()).await;
            let kind = match first {
                Ok(Some(Offer::Kind { folder, verbs })) => Some(Kind { folder, verbs }),
                _ => None,
            };
            let opened = layer.update_in(cx, |layer, window, cx| {
                let run = &request.run;
                let height = highest(window);
                let apps = PopupMenu::build(window, cx, |menu, _, cx| {
                    add_apps(menu.scrollable(true).max_h(height), Apps::Looking, &item, run, cx)
                });
                let rows = rows(&request.items, &request.place, &request.now, kind.as_ref());
                layer.open(rows, request.position, Some(&apps), run, window, cx);
                apps
            });
            let Ok(apps_menu) = opened else { return };
            // The rows of an open menu never move, so what comes now goes into "Open with".
            let mut late = Vec::new();
            while let Some(offer) = offers.next().await {
                let found = match offer {
                    Offer::Kind { folder: false, verbs } => {
                        late = verbs;
                        continue;
                    }
                    Offer::Kind { folder: true, .. } => Apps::NotForFolders,
                    Offer::Apps(apps) => Apps::Found(apps, std::mem::take(&mut late)),
                };
                let filled = apps_menu.update_in(cx, |menu, window, cx| {
                    menu.rebuild(window, cx, |menu, _, cx| add_apps(menu, found, &item, &request.run, cx));
                });
                if filled.is_err() {
                    return;
                }
            }
        }));
    }

    /// Opens a menu with these rows now, in place of the last one.
    pub fn open(
        &mut self,
        rows: Vec<Vec<Row>>,
        position: Point<Pixels>,
        apps: Option<&Entity<PopupMenu>>,
        run: &Run,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if apps.is_none() {
            self.looking = None;
        }
        self.put_away(window, cx);
        if rows.is_empty() {
            return;
        }
        let before = window.focused(cx);
        let height = highest(window);
        let menu = PopupMenu::build(window, cx, |mut menu, _, cx| {
            menu = menu.scrollable(true).max_h(height);
            if let Some(before) = before.clone() {
                menu = menu.action_context(before);
            }
            add_rows(menu, rows, apps, run, cx)
        });
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe(&menu, |layer, _, _: &DismissEvent, cx| layer.close(cx));
        self.open = Some(Open { menu, position, before, _closed: closed });
        cx.notify();
    }

    /// Takes the open menu away for a newer one, and gives the keyboard back if the menu has it.
    fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.take() else { return };
        if let Some(before) = open.before
            && open.menu.focus_handle(cx).contains_focused(window, cx)
        {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        self.looking = None;
        cx.notify();
    }
}

impl Render for MenuLayer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.open.as_ref().map(|open| {
            deferred(anchored().position(open.position).snap_to_window_with_margin(EDGE).child(open.menu.clone()))
                .with_priority(1)
        }))
    }
}

/// In a low window a menu scrolls instead of leaving it.
fn highest(window: &Window) -> Pixels {
    window.viewport_size().height - EDGE * 2.
}

/// Does what a row stands for.
pub fn carry_out(choice: Choice, run: Run, window: &mut Window, cx: &mut App) {
    let shell = Backend::engine(cx).shell;
    match choice {
        // After the menu has closed and the keyboard is back where it was, like for a shortcut.
        Choice::Ask(command) => window.defer(cx, move |window, cx| run(command, window, cx)),
        Choice::Verb(item, verb) => follow(shell.run_verb(item, verb), run, window, cx),
        Choice::ShowInExplorer(place) => follow(shell.show_in_explorer(place), run, window, cx),
        Choice::OpenWith(file) => choose_app(file, run, window, cx),
    }
}

pub fn open_with(file: ItemPath, app: OtherApp, run: Run, window: &mut Window, cx: &mut App) {
    follow(Backend::engine(cx).shell.open_with(file, app), run, window, cx);
}

/// Shows Windows' own app chooser for `file`, and tells the user when that fails.
pub fn choose_app(file: ItemPath, run: Run, window: &mut Window, cx: &mut App) {
    follow(Backend::engine(cx).shell.choose_app(file), run, window, cx);
}

/// Tells the user what went wrong. The work goes on when the menu is gone.
fn follow(job: io::Result<Running<&'static str>>, run: Run, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let mut tell = |code: &str| {
                // The window may be closed by now. Then nobody can be told.
                let _ = cx.update(|window, cx| run(Command::Tell(problem(code)), window, cx));
            };
            let Ok(job) = job else { return tell("failed") };
            while let Some(code) = job.next().await {
                tell(code);
            }
        })
        .detach();
}
