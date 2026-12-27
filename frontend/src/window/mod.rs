//! The window: tabs, panes, address bar, sidebar and status bar. It owns the other
//! screens and carries out every `Command`.

mod actions;
mod address_bar;
mod details;
mod details_panel;
mod going;
mod opening;
mod outside;
mod pane;
mod sidebar;
mod status_bar;
mod tabs;
#[cfg(test)]
#[path = "../../tests/unit/window.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/window/moves.rs"]
mod tests_moves;
#[cfg(test)]
#[path = "../../tests/unit/window/places.rs"]
mod tests_places;
#[cfg(test)]
#[path = "../../tests/unit/window/start.rs"]
mod tests_start;
mod toolbar;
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
    AppContext, Context, Entity, FocusHandle, IntoElement, MouseButton, NavigationDirection, ParentElement, Render,
    ScrollHandle, Styled, Subscription, Window, div, prelude::*, px,
};

pub use opening::{open, open_from_outside, settings_changed, tell};
pub use words::settings_problem;

use crate::{
    app::{self, Backend, Run},
    menus,
    preview::{Preview, PreviewEvent},
    search::Palette,
    transfers::{Ended, Transfers},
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
    details: details::Details,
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
                cx.subscribe_in(&transfers, window, Self::work_ended),
                cx.observe_window_activation(window, |_, window, cx| {
                    if window.is_window_active() {
                        opening::came_to_front(window, cx);
                    }
                }),
                cx.observe_window_bounds(window, |this, window, cx| {
                    this.show_address_end();
                    this.details_follow(window, cx);
                }),
                cx.observe_window_appearance(window, |_, _, cx| app::apply_look(cx)),
                // Without a focus no key would arrive.
                cx.on_focus_lost(window, Self::focus_pane),
            ],
            transfers,
            details: details::Details::default(),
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

    /// Shows the result of file work where the user is looking. It never takes them to another place.
    fn work_ended(&mut self, _: &Entity<Transfers>, ended: &Ended, window: &mut Window, cx: &mut Context<Self>) {
        match &ended.task {
            // Ready to type a better name.
            Task::New { .. } => {
                if let Some(made) = &ended.made {
                    self.select_here(made, true, cx);
                }
            }
            Task::Rename { item, name } if ended.all_done => self.select_here(&item.with_file_name(name), false, cx),
            // Pasting files again that were cut and have moved would only fail.
            Task::Move { items, .. } if ended.all_done => {
                if let Ok(clearing) = Backend::engine(cx).shell.clear_cut_files(items.clone()) {
                    cx.background_spawn(async move { while clearing.next().await.is_some() {} }).detach();
                }
            }
            _ => {}
        }
        // Windows does not tell when something in the Recycle Bin changes.
        let bins: Vec<_> = self
            .panes
            .iter()
            .filter_map(|(key, pane)| {
                (*self.place_of(*key)? == Place::RecycleBin).then(|| pane.shown_folder().cloned())?
            })
            .collect();
        for bin in bins {
            bin.update(cx, |bin, cx| bin.action(ActionId::Refresh, window, cx));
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
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .bg(colors.frame)
                    // In a small window only its icons fit.
                    .child(if f32::from(window.viewport_size().width) < 900. {
                        div().pt(px(6.)).pb(px(12.)).px(px(10.)).child(self.rail(cx))
                    } else {
                        div().pt(px(6.)).pb(px(14.)).px(px(12.)).child(self.sidebar(None, cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .bg(colors.background)
                            .children(self.toolbar(cx))
                            .child(self.panes(cx)),
                    )
                    .children(self.details_panel(window, cx)),
            )
            .child(self.transfers.clone())
            .child(self.status_bar(cx))
            .child(self.preview.clone())
            .child(self.palette.clone())
            .children(self.address.menu())
            .child(menus::layer(window, cx))
    }
}
