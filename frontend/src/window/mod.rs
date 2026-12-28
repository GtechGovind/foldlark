//! The window: tabs, the sidebar and the stack of sheets with the open folder in front. It owns the other
//! screens and carries out every `Command`.

mod actions;
mod address_bar;
mod archives;
mod burning;
mod details;
mod details_panel;
mod fingers;
mod from_outside;
mod gestures;
mod going;
mod head;
mod links;
mod many;
mod opening;
mod outside;
mod pane;
mod pasted;
mod remember;
mod servers;
mod sheets;
mod shelf;
mod shelf_draw;
mod sidebar;
mod spring;
mod stack;
mod tabs;
#[cfg(test)]
#[path = "../../tests/unit/window.rs"]
pub(crate) mod tests;
#[cfg(test)]
#[path = "../../tests/unit/window/archives.rs"]
mod tests_archives;
#[cfg(test)]
#[path = "../../tests/unit/window/moves.rs"]
mod tests_moves;
#[cfg(test)]
#[path = "../../tests/unit/window/places.rs"]
mod tests_places;
#[cfg(test)]
#[path = "../../tests/unit/window/screens.rs"]
mod tests_screens;
#[cfg(test)]
#[path = "../../tests/unit/window/start.rs"]
mod tests_start;
mod tool;
mod touch;
mod touch_bar;
mod words;

use std::{collections::HashMap, rc::Rc};

use backend_core::{
    actions::{ActionId, Focus},
    items::ItemPath,
    logs::Job,
    navigation::{Panes, Place, Side, TabId, Tabs},
    settings::Backspace,
};
use backend_engine::operations::Task;
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, ParentElement, Point, Render, ScrollHandle, Styled,
    Subscription, Window, canvas, div, prelude::*, px,
};

pub use details_panel::when;
pub use from_outside::{can_run_from_outside, open_from_outside, run_from_outside, select_from_outside};
pub use opening::{in_front, open, open_on, settings_changed, start_place, tell};
pub use words::{settings_problem, view_problem};

use crate::{
    app::{self, Backend, Run},
    menus,
    preview::{Preview, PreviewEvent},
    search::Palette,
    sharing::Sharing,
    transfers::{Ended, Transfers},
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
use stack::{Fan, Layout, TOP};

pub struct MainWindow {
    /// The job of opening it, until the first frame.
    start: Option<Job>,
    run: Run,
    focus: FocusHandle,
    tabs: Tabs,
    /// What each visited pane shows. Kept while its tab is open, so switching tabs costs nothing.
    panes: HashMap<(TabId, Side), Pane>,
    /// The tab under the pointer while it is dragged.
    dragged: Option<TabId>,
    going: Option<Going>,
    tab_strip: ScrollHandle,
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
    touch: touch::Touching,
    _touch: gpui::Task<()>,
    pasted: Option<pasted::Pasted>,
    /// Opens what files are held over.
    spring: spring::Spring,
    tool: Option<tool::OpenTool>,
    shelf: shelf::Shelf,
    _remembered: [Subscription; 2],
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    fn new(tabs: Tabs, start: Option<Job>, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
            tabs,
            panes: HashMap::new(),
            dragged: None,
            going: None,
            tab_strip: ScrollHandle::new(),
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
                cx.observe(&transfers, |_, _, cx| cx.notify()),
                cx.observe(&sharing, |_, _, cx| cx.notify()),
                cx.subscribe(&preview, Self::preview_beside),
                cx.subscribe_in(&transfers, window, Self::work_ended),
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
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
            touch: touch::Touching::default(),
            _touch: touch::follow(window, cx),
            pasted: None,
            spring: spring::Spring::default(),
            tool: None,
            shelf: shelf::Shelf::new(cx),
            preview,
            run,
        };
        let from_command = main.start.is_some();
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

    /// Shows the result of file work where the user is looking. It never takes them to another place.
    fn work_ended(&mut self, _: &Entity<Transfers>, ended: &Ended, window: &mut Window, cx: &mut Context<Self>) {
        if let Task::Copy { to, .. } | Task::Move { to, .. } | Task::Link { to, .. } = &ended.task {
            self.select_pasted(to, &ended.placed, cx);
        }
        match &ended.task {
            // From a page that covers the files, so nobody could see it.
            Task::Save { .. } if ended.all_done && self.tool().is_some() => self.tell("tools.saved", window, cx),
            // Ready to type a better name.
            Task::New { .. } | Task::NewFrom { .. } | Task::Save { .. } | Task::Gather { .. } | Task::Admin(_) => {
                if let Some(made) = &ended.made {
                    // Another name would need admin rights again.
                    self.select_here(made, !matches!(ended.task, Task::Admin(_)), cx);
                }
            }
            Task::Extract { .. } | Task::Pack { .. } => {
                if let Some(made) = &ended.made {
                    self.select_here(made, false, cx);
                }
            }
            Task::Fetch { items, reason } if !ended.fetched.is_empty() => {
                self.taken_out(items, *reason, ended.fetched.clone(), window, cx);
            }
            Task::Burn(items) if ended.all_done => self.burn(items.clone(), false, window, cx),
            Task::Rename { item, name } if ended.all_done => self.select_here(&item.with_file_name(name), false, cx),
            Task::Pictures { .. } | Task::Split { .. } | Task::Join(_) => {
                if ended.unchecked {
                    self.tell("tools.split.unchecked", window, cx);
                }
                if let Some(made) = &ended.made {
                    self.select_here(made, false, cx);
                }
            }
            Task::RenameMany(_) => self.renamed_many(ended, window, cx),
            // Pasting files again that were cut and have moved would only fail.
            Task::Move { items, .. } if ended.all_done => {
                if let Ok(clearing) = Backend::engine(cx).shell.clear_cut_files(items.clone()) {
                    cx.background_spawn(async move { while clearing.next().await.is_some() {} }).detach();
                }
            }
            Task::Open(_) if ended.all_done => self.tell("servers.copy_opened", window, cx),
            _ => {}
        }
        if matches!(ended.task, Task::Open(_)) {
            return;
        }
        if let Task::Move { items, .. } = &ended.task
            && ended.all_done
        {
            self.take_off_shelf(items, window, cx);
        }
        self.check_shelf(cx);
        // Nobody tells when something changes in the Recycle Bin, on a server or on some network drives.
        let silent: Vec<_> = self
            .panes
            .iter()
            .filter_map(|(key, pane)| {
                let folder = pane.shown_folder()?;
                let is_bin = *self.place_of(*key)? == Place::RecycleBin;
                (is_bin || folder.read(cx).is_not_watched()).then(|| folder.clone())
            })
            .collect();
        for folder in silent {
            folder.update(cx, |folder, cx| folder.action(ActionId::Refresh, window, cx));
        }
    }

    fn select_here(&self, item: &ItemPath, rename: bool, cx: &mut Context<Self>) {
        let shown = self.current().is_some_and(
            |(_, place)| matches!(&place, Place::Folder(folder) if Some(folder.as_path()) == item.parent()),
        );
        if let (true, Some(name), Some(view)) =
            (shown, item.file_name(), self.active_pane().and_then(Pane::shown_folder).cloned())
        {
            view.update(cx, |view, cx| view.select_name(name.to_string_lossy().into_owned(), rename, cx));
        }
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

    /// The file list moves with Page Up and other keys, so the window's own shortcuts come before it.
    fn on_key_first(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus_now(window, cx);
        if self.escapes_fan(&event.keystroke.key, focus, cx) {
            cx.stop_propagation();
        } else if app::action_for_key(event, Focus::Other).is_some() && focus == Focus::Files {
            self.on_key(event, window, cx);
        }
    }

    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A question must be answered first.
        if gpui_component::WindowExt::has_active_dialog(window, cx) {
            return;
        }
        if let Some(mut action) = app::action_for_key(event, self.focus_now(window, cx)) {
            cx.stop_propagation();
            let backspace = event.keystroke.key == "backspace";
            if backspace && Backend::engine(cx).settings.read(|settings| settings.backspace) == Backspace::Up {
                action = ActionId::GoUp;
            }
            self.run_action(action, window, cx);
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(start) = self.start.take() {
            // By then this one is on the screen.
            window.on_next_frame(|_, cx| {
                start.step(".first_frame", None);
                start.done(None);
                app::after_first_frame(cx);
            });
        }
        self.drop_old_tool();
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
        let shelf = self.shelf(window, cx);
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
            .children(self.address.places.as_ref().and_then(|places| places.element()))
            .child(menus::layer(window, cx))
    }
}
