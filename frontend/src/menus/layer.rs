//! Where the menu lives in the window: opens it, fills in what comes later, and closes it.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    navigation::{Place, is_remote},
    settings::MenuEdit,
};
use backend_engine::{Running, shell::Offer};
use gpui::{
    App, Context, Entity, FutureExt, Global, Pixels, Point, ScrollHandle, SharedString, Task, WeakEntity, Window,
    WindowId,
};

use super::{
    Request, add_ons,
    edit::{Plain, edited, kind_of},
    editor::{Editing, Naming, ending},
    items::{Apps, Kind, apps_menu, menu},
    open::{Beside, Open},
    others,
    own::add_rows,
    place,
    rows::Menu,
    work::carry_out,
};
use crate::app::{Backend, Run};

/// How long the menu waits to know whether an item is a folder. Normally that takes a few
/// milliseconds. The whole menu must be there after 50, also when a network folder does not answer.
const PATIENCE: Duration = Duration::from_millis(30);
/// The pointer may cross other rows on its way to the menu beside.
const CROSSING: Duration = Duration::from_millis(180);

/// The layer above everything else in the window. At most one menu is open, with one beside it.
#[derive(Default)]
pub struct MenuLayer {
    pub(super) open: Option<Open>,
    /// Asks Windows about the item. A newer menu replaces it, and with it the old answers.
    looking: Option<Task<()>>,
    /// Asks other programs what they add.
    pub(super) others: Vec<Task<()>>,
    /// Looks for the user's scripts.
    pub(super) scripts: Option<Task<()>>,
    /// How many rows they added the last time, so that there is room for them.
    pub(super) usual_others: Option<usize>,
    /// Entries with a place of their own that did not come the last time. No room is kept for them.
    pub(super) missed: HashSet<SharedString>,
    /// The last menu that can be changed, before the user's changes.
    pub(super) plain: Plain,
    /// The user types another name for an entry.
    pub(super) naming: Option<Naming>,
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

/// The menu with what the settings add to it.
fn whole(request: &Request, kind: Option<&Kind>, cx: &App) -> Menu {
    let mut menu = menu(&request.items, &request.place, &request.now, &request.shown, kind);
    if matches!(request.place, Place::Folder(_)) {
        let own = Backend::engine(cx).settings.read(|settings| settings.own_commands.clone());
        add_rows(&mut menu, &request.items, &request.now, &own, kind.is_some_and(|kind| !kind.folder));
    }
    menu
}

impl MenuLayer {
    /// Opens the menu, at the latest after [`PATIENCE`].
    pub fn show(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let job = Job::start(events::MENU_OPEN);
        let one = match (&request.items[..], &request.place) {
            ([item], Place::Folder(_) | Place::Home) => Some(item.clone()),
            _ => None,
        };
        if let Some(item) = one.as_ref().filter(|item| is_remote(item)) {
            // Windows knows nothing about it, and the list does.
            let kind = Kind { folder: request.is_folder, verbs: Vec::new() };
            let menu = menu(std::slice::from_ref(item), &request.place, &request.now, &request.shown, Some(&kind));
            return self.open(menu, request.position, request.run, window, cx);
        }
        // When no thread can start, the menu opens with what is known.
        let offers = one.and_then(|item| Some((Backend::engine(cx).shell.offers(item.clone()).ok()?, item)));
        let Some((offers, item)) = offers else {
            self.close(window, cx);
            return self.open_for(&request, None, job, window, cx);
        };
        self.show_one(request, item, offers, job, window, cx);
    }

    /// Opens the menu of one item as soon as its kind is known, and fills in the apps later.
    pub fn show_one(
        &mut self,
        request: Request,
        item: ItemPath,
        offers: Running<Offer>,
        job: Job,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close(window, cx);
        self.looking = Some(cx.spawn_in(window, async move |layer, cx| {
            let first = offers.next().with_timeout(PATIENCE, cx.background_executor()).await;
            let kind = match first {
                Ok(Some(Offer::Kind { folder, verbs })) => Some(Kind { folder, verbs }),
                _ => None,
            };
            let opened = layer.update_in(cx, |layer, window, cx| {
                layer.open_for(&request, kind.as_ref(), job, window, cx);
            });
            if opened.is_err() {
                return;
            }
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
                let filled = layer.update(cx, |layer, cx| {
                    if let Some(open) = &mut layer.open {
                        let apps = apps_menu(found, &item);
                        open.menu.set_apps(apps.clone());
                        layer.plain.menu.set_apps(apps);
                        cx.notify();
                    }
                });
                if filled.is_err() {
                    return;
                }
            }
        }));
    }

    /// Opens the big menu and asks other programs what they add to it.
    fn open_for(
        &mut self,
        request: &Request,
        kind: Option<&Kind>,
        job: Job,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = whole(request, kind, cx);
        if let [item] = &request.items[..] {
            menu.set_apps(apps_menu(Apps::Looking, item));
        }
        let target = others::target(request);
        if let Some(target) = &target {
            let is_folder = kind.map_or(request.is_folder, |kind| kind.folder);
            menu.groups.extend(add_ons::row(target, is_folder, &request.run, cx).map(|row| vec![row]));
        }
        let room = target.as_ref().map_or(0, |_| self.room_for_others(cx));
        let has_others = target.is_some() && Backend::engine(cx).settings.read(|settings| settings.other_menus);
        if menu.is_empty() {
            return;
        }
        self.plain = Plain { kind: kind_of(&request.items, &request.place, kind), menu };
        let edit = Backend::engine(cx).settings.read(|settings| settings.menu(&self.plain.kind));
        let is_awaited = |id: &str| has_others && !self.missed.contains(id);
        let mut menu = edited(&self.plain.menu, &edit, false, &is_awaited);
        ending(&mut menu, Editing { corner: request.position, run: request.run.clone() });
        let count = menu.all().count();
        self.place(menu, room, request.position, request.run.clone(), window, cx);
        if let Some(open) = &mut self.open {
            open.edit = edit;
        }
        if let Some(target) = target {
            self.ask_scripts(&target.items, request.run.clone(), cx);
            self.ask_others(target, cx);
        }
        job.done(Some(count as u64));
    }

    /// Opens this menu now, in place of the last one.
    pub fn open(&mut self, menu: Menu, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        self.place(menu, 0, position, run, window, cx);
    }

    /// `more` rows may come later.
    fn place(
        &mut self,
        menu: Menu,
        more: usize,
        position: Point<Pixels>,
        run: Run,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if menu.is_empty() {
            return;
        }
        let before = window.focused(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Something else took the keyboard, or the user went to another window.
        let left = cx.on_focus_out(&focus, window, |layer, _, _, cx| {
            layer.forget(cx);
        });
        self.open = Some(Open {
            corner: place::corner(&menu, more, position, window.viewport_size()),
            menu,
            at: None,
            scroll: ScrollHandle::new(),
            beside: None,
            crossing: None,
            focus,
            before,
            run,
            edit: MenuEdit::default(),
            _left: left,
        });
        cx.notify();
    }

    /// Takes the menu away and gives the keyboard back.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.forget(cx) else { return };
        if let Some(before) = open.before
            && open.focus.is_focused(window)
        {
            before.focus(window, cx);
        }
    }

    /// Takes the menu off the screen and stops everything that was asked for it.
    fn forget(&mut self, cx: &mut Context<Self>) -> Option<Open> {
        self.looking = None;
        self.others.clear();
        self.scripts = None;
        self.naming = None;
        let mut open = self.open.take()?;
        for picture in open.menu.take_pictures() {
            cx.drop_image(picture, None);
        }
        cx.notify();
        Some(open)
    }

    /// The pointer came to a row of the first menu.
    pub(super) fn point(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        match &open.beside {
            Some(beside) if beside.of == at => open.crossing = None,
            Some(_) => {
                open.crossing = Some(cx.spawn_in(window, async move |layer, cx| {
                    cx.background_executor().timer(CROSSING).await;
                    let _ = layer.update(cx, |layer, cx| layer.light(at, cx));
                }));
            }
            None => self.light(at, cx),
        }
    }

    /// The pointer came to a row of the menu beside.
    pub(super) fn point_beside(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        open.crossing = None;
        if let Some(beside) = &mut open.beside {
            (beside.at, beside.has_keyboard) = (Some(at), true);
        }
        cx.notify();
    }

    fn light(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        open.crossing = None;
        open.at = Some(at);
        open.beside = open.menu.row(at).is_some_and(|row| row.sub.is_some()).then(|| Beside::new(at));
        cx.notify();
    }

    /// A row was clicked, or Enter pressed on it.
    pub(super) fn choose(&mut self, is_beside: bool, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let menu = if is_beside { open.menu_beside() } else { Some(&open.menu) };
        let Some(row) = menu.and_then(|menu| menu.row(at)).filter(|row| row.blocked.is_none()) else { return };
        if row.sub.is_some() {
            return self.light(at, cx);
        }
        let (choice, run) = (row.choice.clone(), open.run.clone());
        self.close(window, cx);
        carry_out(choice, run, window, cx);
    }
}
