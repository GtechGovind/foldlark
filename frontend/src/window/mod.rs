//! The window: tabs, the sidebar and the stack of sheets with the open folder in front. It owns the other
//! screens and carries out every `Command`.

mod actions;
mod address_bar;
mod archives;
mod burning;
mod cloud;
mod cover;
mod details;
mod details_panel;
mod details_sum;
mod drive_tools;
mod ejecting;
mod ended;
mod fingers;
mod frame_times;
mod from_outside;
mod gestures;
mod going;
mod head;
mod keys;
mod links;
mod many;
mod network;
mod opening;
mod outside;
mod pane;
mod panes;
mod pasted;
mod remember;
mod servers;
mod session;
mod sheets;
mod shelf;
mod shelf_draw;
mod sidebar;
mod spring;
mod stack;
mod tabs;
mod terminal;
#[cfg(test)]
#[path = "../../tests/unit/window.rs"]
pub(crate) mod tests;
#[cfg(test)]
#[path = "../../tests/unit/window/archives.rs"]
mod tests_archives;
#[cfg(test)]
#[path = "../../tests/unit/window/compare.rs"]
mod tests_compare;
#[cfg(test)]
#[path = "../../tests/unit/window/duplicates.rs"]
mod tests_duplicates;
#[cfg(test)]
#[path = "../../tests/unit/window/found.rs"]
mod tests_found;
#[cfg(test)]
#[path = "../../tests/unit/window/moves.rs"]
mod tests_moves;
#[cfg(test)]
#[path = "../../tests/unit/window/places.rs"]
mod tests_places;
#[cfg(test)]
#[path = "../../tests/unit/window/portable.rs"]
mod tests_portable;
#[cfg(test)]
#[path = "../../tests/unit/window/screens.rs"]
mod tests_screens;
#[cfg(test)]
#[path = "../../tests/unit/window/session.rs"]
mod tests_session;
#[cfg(test)]
#[path = "../../tests/unit/window/start.rs"]
mod tests_start;
#[cfg(test)]
#[path = "../../tests/unit/window/sync.rs"]
mod tests_sync;
#[cfg(test)]
#[path = "../../tests/unit/window/tags.rs"]
mod tests_tags;
mod toolbar;
mod touch;
mod touch_bar;
mod travel;
pub(crate) mod words;
mod workspaces;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};

use backend_core::{
    items::ItemPath,
    logs::Job,
    navigation::{Panes, Place, Side, Tab, TabId, Tabs, is_remote},
    settings::WindowPlace,
};
use backend_engine::archives::may_be_inside;
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, Pixels, Point, Render, ScrollHandle, Styled,
    Subscription, Window, canvas, div, prelude::*, px,
};

pub use details_panel::when;
pub use from_outside::{
    can_run_from_outside, go_from_outside, open_from_outside, run_from_outside, select_from_outside,
};
pub use opening::{in_front, open, open_on, say, settings_changed, start_place, tell};
pub use session::{open_first, open_waiting, quit};
pub use words::{settings_problem, view_problem};

use crate::{
    app::{self, Backend, Run},
    menus,
    preview::{Preview, PreviewEvent},
    search::Palette,
    sharing::Sharing,
    tools,
    transfers::Transfers,
    ui::{
        motion::Slide,
        theme::{self, colors, sizes},
    },
};
use address_bar::AddressBar;
use gestures::Gesture;
use going::{Going, Missing};
use pane::Pane;
use sidebar::Sidebar;
pub use stack::TOP;
use stack::{Fan, Layout};

pub struct MainWindow {
    /// The job of opening it, until the first frame.
    start: Option<Job>,
    run: Run,
    focus: FocusHandle,
    tabs: Tabs,
    /// The name of the workspace that these tabs belong to.
    workspace: Option<String>,
    /// What each visited pane shows. Kept while its tab is open, so switching tabs costs nothing.
    panes: HashMap<(TabId, Side), Pane>,
    /// Tabs that were brought back and not shown yet, so their folders may be gone.
    unchecked: HashSet<TabId>,
    /// Where the window is, for the next start.
    place: Option<WindowPlace>,
    /// The tab under the pointer while it is dragged.
    dragged: Option<TabId>,
    going: Option<Going>,
    tab_strip: ScrollHandle,
    /// How wide the active tab was drawn. It changes with its name.
    tab_width: Rc<Cell<Pixels>>,
    /// How wide the strip was, and how much of it was out of sight.
    tab_room: Rc<Cell<(Pixels, Pixels)>>,
    address: AddressBar,
    sidebar: Sidebar,
    /// The sheets behind the open one, slid apart.
    fan: Fan,
    /// How far two fingers have moved the open sheet to the side.
    swiped: Slide,
    gesture: Gesture,
    /// How far the fingers have moved since they touched.
    fingers: Point<f32>,
    preview: Entity<Preview>,
    /// What the preview shows, so that it starts again only for another file.
    previewed: Option<ItemPath>,
    palette: Entity<Palette>,
    transfers: Entity<Transfers>,
    sharing: Entity<Sharing>,
    connecting: servers::Connecting,
    details: details::Details,
    together: details_sum::Together,
    frame_times: frame_times::FrameTimes,
    /// The first press of a shortcut with two.
    begun: Option<keys::Begun>,
    touch: touch::Touching,
    _touch: gpui::Task<()>,
    pasted: Option<pasted::Pasted>,
    began: Vec<pasted::Began>,
    /// Opens what files are held over.
    spring: spring::Spring,
    cover: Option<cover::OpenCover>,
    /// The last page of each tab that renames many items, until they have their new names. So no step is lost.
    renames: Vec<(TabId, Entity<tools::BatchRename>)>,
    shelf: shelf::Shelf,
    terminal: terminal::TerminalPanel,
    _remembered: [Subscription; 3],
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    fn new(opened: opening::New, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let opening::New { tabs, start, is_restored, workspace, .. } = opened;
        let this = cx.weak_entity();
        let run: Run = Rc::new(move |command, window, cx| {
            let this = this.clone();
            // Later, because the screen that asks may be in the middle of an update that we started.
            window.defer(cx, move |window, cx| {
                // The window may be closing. Then there is nothing left to do.
                let _ = this.update(cx, |this, cx| this.run(command, window, cx));
            });
        });
        let transfers = cx.new(|cx| Transfers::new(run.clone(), window, cx));
        let preview = cx.new(|cx| Preview::new(run.clone(), window, cx));
        let sharing = Sharing::join(run.clone(), window, cx);
        let mut main = Self {
            start,
            focus: cx.focus_handle(),
            unchecked: if is_restored { tabs.all().iter().map(Tab::id).collect() } else { HashSet::new() },
            place: remember::now(window),
            tabs,
            workspace,
            panes: HashMap::new(),
            dragged: None,
            going: None,
            tab_strip: ScrollHandle::new(),
            tab_width: Rc::default(),
            tab_room: Rc::default(),
            address: AddressBar::new(window, cx),
            sidebar: Sidebar::new(window, cx),
            fan: Fan::default(),
            swiped: Slide::default(),
            gesture: Gesture::default(),
            fingers: Point::default(),
            previewed: None,
            palette: cx.new(|cx| Palette::new(run.clone(), window, cx)),
            _remembered: remember::follow(window, cx),
            _subscriptions: vec![
                cx.observe(&transfers, |_, _, cx| {
                    // Later, because the work is being changed right now.
                    cx.defer(app::taskbar::work_changed);
                    cx.notify();
                }),
                cx.observe(&sharing, |_, _, cx| cx.notify()),
                cx.subscribe(&preview, Self::preview_beside),
                cx.subscribe_in(&transfers, window, Self::work_ended),
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        // Other programs may have renamed or moved what has a tag.
                        Backend::engine(cx).organise.check();
                        opening::came_to_front(window, cx);
                        // Other apps may have moved something meanwhile.
                        this.check_shelf(cx);
                        // Another app may have put something else on the clipboard.
                        if !Backend::engine(cx).shell.can_paste() {
                            crate::files::set_cut(Vec::new(), cx);
                        }
                    }
                }),
                cx.observe_window_bounds(window, |this, window, cx| {
                    if !Layout::of(window, cx).is_small {
                        this.sidebar.popup = None;
                    }
                    this.details_follow(window, cx);
                }),
                cx.observe_window_appearance(window, |_, _, cx| app::apply_look(cx)),
                // Without a focus no key would arrive.
                cx.on_focus_lost(window, Self::focus_pane),
            ],
            transfers,
            sharing,
            connecting: servers::Connecting::default(),
            details: details::Details::default(),
            together: details_sum::Together::default(),
            frame_times: frame_times::FrameTimes::default(),
            begun: None,
            touch: touch::Touching::default(),
            _touch: touch::follow(window, cx),
            pasted: None,
            began: Vec::new(),
            spring: spring::Spring::default(),
            cover: None,
            renames: Vec::new(),
            shelf: shelf::Shelf::new(cx),
            terminal: terminal::TerminalPanel::default(),
            preview,
            run,
        };
        let from_command = main.start.is_some() && !is_restored;
        tools::follow(cx);
        main.show_tab(window, cx);
        if from_command {
            main.check_place(Missing::Home, window, cx);
        }
        main
    }

    /// The panes of the active tab. `None` only while the window closes.
    fn active_panes(&self) -> Option<&Panes> {
        self.tabs.active().map(|tab| &tab.panes)
    }

    /// The folder on screen. `None` for Home and other pages.
    fn open_folder(&self) -> Option<ItemPath> {
        match &self.active_panes()?.active().current().place {
            Place::Folder(folder) => Some(folder.clone()),
            _ => None,
        }
    }

    /// The folder on screen when Windows and other programs can work in it: not in an archive, not on a server.
    fn folder_on_disk(&self, cx: &Context<Self>) -> Option<ItemPath> {
        let folder = self.open_folder().filter(|folder| !is_remote(folder))?;
        let view = self.active_pane()?.shown_folder()?.read(cx);
        let facts = view.facts();
        // Only the list of an archive says that it is one, so without a list the name must do.
        let is_unknown = facts.is_loading || facts.shown + facts.filtered_out == 0;
        let is_packed = view.archive().is_some() || is_unknown && may_be_inside(&folder);
        (!is_packed).then_some(folder)
    }

    fn active_pane(&self) -> Option<&Pane> {
        self.panes.get(&self.active_key()?)
    }

    /// The cards of a small window, where the sidebar is too narrow for them.
    fn floating_cards(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cards = [self.sharing.read(cx).card(cx), self.transfers.read(cx).floating_card(cx)];
        let card =
            |card| div().occlude().rounded(px(12.)).bg(colors(cx).panel).shadow(theme::shadow(true, cx)).child(card);
        let place = div().absolute().left(px(64.)).bottom(px(26.)).w(px(210.)).flex().flex_col().gap(px(8.));
        place.children(cards.into_iter().flatten().map(card).collect::<Vec<_>>())
    }

    fn active_key(&self) -> Option<(TabId, Side)> {
        self.tabs.active().map(|tab| (tab.id(), tab.panes.active_side()))
    }

    /// The active pane and what it shows.
    fn current(&self) -> Option<((TabId, Side), Place)> {
        let key = self.active_key()?;
        Some((key, self.place_of(key)?.clone()))
    }

    /// The arrows of the preview move the selection, and the preview follows the selection.
    fn preview_beside(&mut self, _: Entity<Preview>, event: &PreviewEvent, cx: &mut Context<Self>) {
        if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
            folder.update(cx, |folder, cx| match event {
                PreviewEvent::Go(item) => {
                    if let Some(name) = item.file_name() {
                        folder.select_name(name.to_string_lossy().into_owned(), false, cx);
                    }
                }
                beside => folder.select_beside(*beside == PreviewEvent::Next, cx),
            });
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = Instant::now();
        if let Some(start) = self.start.take() {
            // By then this one is on the screen.
            window.on_next_frame(|_, cx| {
                start.step(".first_frame", None);
                start.done(None);
                // Later, because it has things to say, and this window cannot be told anything while it is drawn.
                cx.defer(app::after_first_frame);
            });
        }
        self.drop_old_cover();
        let layout = Layout::of(window, cx);
        let front = self.front(f32::from(layout.sheets.size.width), window, cx);
        let stack = self.stack(&layout, front, window, cx);
        let side = div().absolute().top(px(6.));
        let side = if layout.is_small {
            side.left(px(10.)).bottom(px(12.)).child(self.rail(cx))
        } else {
            let cards = [self.sharing.read(cx).card(cx), self.transfers.read(cx).card(cx)];
            let cards = cards.into_iter().flatten().collect();
            side.left(px(12.)).bottom(px(14.)).child(self.sidebar(cards, cx))
        };
        let has_times = Backend::engine(cx).settings.read(|settings| settings.show_frame_times);
        let shelf = self.shelf_card(layout.sheets.left(), window, cx);
        let (this, files, colors) = (cx.entity(), cx.entity(), colors(cx));
        div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key_first))
            .on_key_down(cx.listener(Self::on_key))
            .on_drag_move(cx.listener(Self::files_move))
            .relative()
            .size_full()
            .bg(colors.frame)
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .font_family(theme::FONT)
            // The first of all, so that it sees every scroll before the lists do.
            .child(canvas(|_, _, _| {}, move |_, (), window, _| Self::watch(this, window)).absolute())
            .child(canvas(|_, _, _| {}, move |_, (), window, _| Self::watch_files(files, window)).absolute())
            .child(self.title_bar(&layout, window, cx))
            // Below the title bar, so that popups of the stack do not lie under it.
            .child(div().absolute().top(px(TOP)).left_0().right_0().bottom_0().child(side).child(stack))
            .children(layout.is_small.then(|| self.floating_cards(cx)))
            .children(shelf)
            .child(self.transfers.clone())
            .child(self.sharing.clone())
            .child(self.preview.clone())
            .child(self.palette.clone())
            .children(self.begun_keys(cx))
            .child(menus::layer(window, cx))
            .children(has_times.then(|| self.frame_times.draw(started, cx)))
    }
}
