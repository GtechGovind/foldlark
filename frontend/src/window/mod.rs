//! The window: tabs, panes, address bar, sidebar and status bar. It owns the other
//! screens and carries out every `Command`.

mod actions;
mod address_bar;
mod going;
mod opening;
mod outside;
mod pane;
mod place_menu;
mod sections;
mod sidebar;
mod sidebar_rows;
mod status_bar;
mod tab_bar;
mod tab_moves;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_moves;
#[cfg(test)]
mod tests_places;
#[cfg(test)]
mod tests_start;
mod words;

use std::{collections::HashMap, rc::Rc};

use backend_core::{
    actions::Focus,
    items::ItemPath,
    logs::Job,
    navigation::{Panes, Place, Side, TabId, Tabs},
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, MouseButton, NavigationDirection, ParentElement, Render,
    ScrollHandle, Styled, Subscription, Window, div, prelude::*, px,
};

pub use opening::{open, open_from_outside, settings_changed, tell};
pub use words::settings_problem;

use crate::{
    app::{self, Run},
    menus,
    preview::{Preview, PreviewEvent},
    search::Palette,
    transfers::Transfers,
    ui::theme::{self, colors},
};
use address_bar::AddressBar;
use going::{Going, Missing};
use pane::Pane;
use sidebar::Sidebar;
use status_bar::FreeSpace;

pub struct MainWindow {
    /// The start-up job, until the first frame.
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
    free: FreeSpace,
    /// Transfers that ran when we last looked. When it falls to none, the free space changed.
    transfers_running: usize,
    preview: Entity<Preview>,
    /// What the preview shows, so that it starts again only for another file.
    previewed: Option<ItemPath>,
    palette: Entity<Palette>,
    transfers: Entity<Transfers>,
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
            free: FreeSpace::default(),
            transfers_running: 0,
            previewed: None,
            palette: cx.new(|cx| Palette::new(run.clone(), window, cx)),
            _subscriptions: vec![
                cx.observe_in(&transfers, window, Self::transfers_changed),
                cx.subscribe(&preview, Self::preview_beside),
                cx.observe_window_activation(window, |_, window, cx| {
                    if window.is_window_active() {
                        opening::came_to_front(window, cx);
                    }
                }),
                cx.observe_window_appearance(window, |_, _, cx| {
                    let theme = app::Backend::engine(cx).settings.read(|settings| settings.theme);
                    theme::apply(theme, cx);
                }),
                // Without a focus no key would arrive.
                cx.on_focus_lost(window, Self::focus_pane),
            ],
            transfers,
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

    fn active_key(&self) -> Option<(TabId, Side)> {
        self.tabs.active().map(|tab| (tab.id(), tab.panes.active_side()))
    }

    /// The active pane and what it shows.
    fn current(&self) -> Option<((TabId, Side), Place)> {
        let key = self.active_key()?;
        Some((key, self.place_of(key)?.clone()))
    }

    fn transfers_changed(&mut self, transfers: Entity<Transfers>, window: &mut Window, cx: &mut Context<Self>) {
        let running = transfers.read(cx).running();
        if running == 0 && self.transfers_running > 0 {
            self.read_free_space(window, cx);
        }
        self.transfers_running = running;
        cx.notify();
    }

    /// The arrows of the preview move the selection, and the preview follows the selection.
    fn preview_beside(&mut self, _: Entity<Preview>, event: &PreviewEvent, cx: &mut Context<Self>) {
        if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
            folder.update(cx, |folder, cx| folder.select_beside(*event == PreviewEvent::Next, cx));
        }
    }

    /// The file list moves with Page Up and other keys, so the window's own shortcuts come before it.
    fn on_key_first(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if app::action_for_key(event, Focus::Other).is_some() && self.focus_now(window, cx) == Focus::Files {
            self.on_key(event, window, cx);
        }
    }

    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A question must be answered first.
        if gpui_component::WindowExt::has_active_dialog(window, cx) {
            return;
        }
        if let Some(action) = app::action_for_key(event, self.focus_now(window, cx)) {
            cx.stop_propagation();
            self.run_action(action, window, cx);
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(start) = self.start.take() {
            // By then this one is on the screen.
            window.on_next_frame(|_, cx| {
                start.step(".window.first_frame", None);
                start.done(None);
                app::after_first_frame(cx);
            });
        }
        let colors = colors(cx);
        let go = |action| {
            cx.listener(move |this: &mut Self, _: &gpui::MouseDownEvent, window, cx| {
                this.run_action(action, window, cx);
            })
        };
        use backend_core::actions::ActionId::{GoBack, GoForward};
        div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key_first))
            .on_key_down(cx.listener(Self::on_key))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.dragged = None))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), go(GoBack))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), go(GoForward))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors.text)
            .text_size(px(14.))
            .font_family(theme::FONT)
            .child(self.title_bar(window, cx))
            .child(self.address_bar(cx))
            .child(div().flex_1().min_h_0().flex().bg(colors.background).child(self.sidebar(cx)).child(self.panes(cx)))
            .child(self.status_bar(cx))
            .child(self.transfers.clone())
            .child(self.preview.clone())
            .child(self.palette.clone())
            .children(self.address.menu())
            .child(menus::layer(window, cx))
    }
}
