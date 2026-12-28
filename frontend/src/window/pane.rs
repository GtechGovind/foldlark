//! One or two panes, each with a folder or Home.

use backend_core::{
    actions::ActionId,
    items::SavedSelection,
    navigation::{Place, Side, TabId},
};
use backend_engine::{drives::Drive, operations::Task as Work};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::Sizable;

use super::MainWindow;
use crate::{
    files::{FolderFacts, FolderView},
    home::HomeView,
    settings::SettingsView,
    tools::ToolView,
    ui::{controls::icon_button, motion, text::t, theme::colors},
};

/// What one side of a tab shows. The views are made when first needed and then kept.
pub struct Pane {
    /// Around the view, so we can tell which pane has the keyboard.
    pub focus: FocusHandle,
    pub folder: Option<Entity<FolderView>>,
    home: Option<Entity<HomeView>>,
    settings: Option<Entity<SettingsView>>,
    tool: Option<ToolView>,
    /// Which of these is on screen.
    place: Place,
    /// Looks whether the folder exists. Dropping it cancels the look.
    pub check: Option<Task<()>>,
    /// Counts the places shown, so that each one comes in once.
    shown: usize,
    /// Whether the last step led into a folder of the one before, and not up or back.
    is_deeper: bool,
    observed: Option<Subscription>,
}

impl Pane {
    fn new(cx: &mut Context<MainWindow>) -> Self {
        Self {
            focus: cx.focus_handle(),
            folder: None,
            home: None,
            settings: None,
            tool: None,
            place: Place::Home,
            check: None,
            shown: 0,
            is_deeper: true,
            observed: None,
        }
    }

    /// The folder on screen, `None` on Home.
    pub fn shown_folder(&self) -> Option<&Entity<FolderView>> {
        self.folder.as_ref().filter(|_| !matches!(self.place, Place::Home | Place::Settings | Place::Tool(_)))
    }

    /// The page of a tool on screen.
    pub fn shown_tool(&self) -> Option<&ToolView> {
        self.tool.as_ref().filter(|_| matches!(self.place, Place::Tool(_)))
    }

    /// Home shows what is new on a drive that was plugged in.
    pub fn drives_changed(&self, drives: &[Drive], cx: &mut App) {
        if let Some(home) = &self.home {
            home.update(cx, |home, cx| home.drives_changed(drives, cx));
        }
    }

    /// Also one that is not on screen: going back must not show what is gone.
    pub fn work_ended(&self, task: &Work, cx: &mut App) {
        if let Some(tool) = &self.tool {
            tool.work_ended(task, cx);
        }
    }

    pub fn facts(&self, cx: &App) -> FolderFacts {
        self.shown_folder().map(|folder| folder.read(cx).facts()).unwrap_or_default()
    }

    /// The scroll and selection to keep, `None` on Home.
    pub fn position(&self, cx: &App) -> Option<(f32, SavedSelection)> {
        self.shown_folder().map(|folder| folder.read(cx).position())
    }

    pub fn refresh_home(&self, cx: &mut Context<MainWindow>) {
        if let Some(home) = self.home.as_ref().filter(|_| self.place == Place::Home) {
            home.update(cx, HomeView::refresh);
        }
    }
}

impl MainWindow {
    /// Shows the active tab, also when it was never on screen, and gives it the keyboard.
    pub(super) fn show_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active() else { return };
        let (id, is_split) = (tab.id(), tab.panes.is_split());
        if let Some(at) = self.tabs.all().iter().position(|tab| tab.id() == id) {
            self.tab_strip.scroll_to_item(at);
        }
        for side in [Side::Left, Side::Right].into_iter().take(1 + usize::from(is_split)) {
            if !self.panes.contains_key(&(id, side)) {
                self.show_place((id, side), window, cx);
            }
        }
        self.pane_changed(window, cx);
        self.focus_pane(window, cx);
    }

    /// Shows where the history of this pane is now.
    pub(super) fn show_place(&mut self, key: (TabId, Side), window: &mut Window, cx: &mut Context<Self>) {
        let Some(visit) = self.tabs.get(key.0).and_then(|tab| tab.panes.side(key.1)) else { return };
        let visit = visit.current().clone();
        let run = self.run.clone();
        let pane = self.panes.entry(key).or_insert_with(|| Pane::new(cx));
        pane.check = None;
        pane.shown += 1;
        pane.is_deeper = !is_above(&visit.place, &pane.place);
        pane.place = visit.place.clone();
        if pane.place == Place::Settings {
            pane.settings.get_or_insert_with(|| cx.new(|cx| SettingsView::new(run, window, cx)));
        } else if let Place::Tool(tool) = &pane.place {
            // Going back finds the page as it was.
            if pane.tool.as_ref().is_none_or(|view| view.tool() != tool) {
                pane.tool = Some(ToolView::new(tool.clone(), run, window, cx));
            }
        } else if pane.place == Place::Home {
            match &pane.home {
                Some(home) => home.update(cx, HomeView::refresh),
                None => {
                    pane.home = Some(cx.new(|cx| {
                        let mut home = HomeView::new(run, window, cx);
                        home.drives_changed(&self.sidebar.drives, cx);
                        home
                    }));
                }
            }
        } else if let Some(folder) = &pane.folder {
            folder.update(cx, |folder, cx| folder.open(&visit, window, cx));
        } else {
            let folder = cx.new(|cx| {
                let mut folder = FolderView::new(visit.place.clone(), run, window, cx);
                if visit.scroll > 0. || !visit.selection.names.is_empty() {
                    folder.open(&visit, window, cx);
                }
                folder
            });
            pane.observed = Some(cx.observe_in(&folder, window, |this, _, window, cx| this.folder_changed(window, cx)));
            pane.folder = Some(folder);
        }
        if self.active_key() == Some(key) {
            self.pane_changed(window, cx);
            self.focus_pane(window, cx);
        }
    }

    /// The active pane shows something else, or another pane is active.
    fn pane_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.address.stop();
        if let Some((id, is_split)) = self.tabs.active().map(|tab| (tab.id(), tab.panes.is_split())) {
            for side in [Side::Left, Side::Right] {
                if let Some(folder) = self.panes.get(&(id, side)).and_then(|pane| pane.folder.as_ref()) {
                    folder.update(cx, |folder, cx| folder.set_split(is_split, cx));
                }
            }
            for ((tab, _), pane) in &self.panes {
                if let Some(folder) = &pane.folder {
                    folder.update(cx, |folder, cx| folder.set_hidden(*tab != id, cx));
                }
            }
        }
        if let Some(panes) = self.active_panes() {
            window.set_window_title(&self.place_name(&panes.active().current().place, cx));
        }
        // The sheets behind are others now. Their folders are read again when they are opened.
        self.close_fan(cx);
        self.details_follow(window, cx);
        cx.notify();
    }

    fn folder_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_going(cx);
        self.details_follow(window, cx);
        // The preview follows the selection.
        if self.preview.read(cx).is_open()
            && let Some(folder) = self.active_pane().and_then(Pane::shown_folder)
            && folder.read(cx).facts().selected == 1
            && let Some(item) = folder.read(cx).selected().pop()
            && self.previewed.as_ref() != Some(&item)
        {
            self.show_preview(item, window, cx);
        }
        cx.notify();
    }

    /// Puts the keyboard in the active pane.
    pub(super) fn focus_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.active_pane() else { return };
        pane.focus.focus(window, cx);
        if let Some(folder) = pane.shown_folder().cloned() {
            folder.update(cx, |folder, cx| folder.focus(window, cx));
        } else if let Some(tool) = pane.shown_tool().cloned() {
            tool.focus(window, cx);
        }
    }

    fn activate_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        // A click outside the address ends typing in it.
        self.address.stop();
        cx.notify();
        let Some(tab) = self.tabs.active_mut() else { return };
        if tab.panes.active_side() != side {
            tab.panes.activate(side);
            self.pane_changed(window, cx);
        }
    }

    pub(super) fn switch_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active_mut() {
            tab.panes.switch_side();
        }
        self.pane_changed(window, cx);
        self.focus_pane(window, cx);
    }

    /// Splits the tab, or keeps only the active pane.
    pub(super) fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active_mut() else { return };
        let (id, active) = (tab.id(), tab.panes.active_side());
        tab.panes.toggle_split();
        if !tab.panes.is_split()
            && let Some(right) = self.panes.remove(&(id, Side::Right))
            && active == Side::Right
        {
            self.panes.insert((id, Side::Left), right);
        }
        self.show_tab(window, cx);
    }

    fn close_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active_mut() {
            tab.panes.activate(match side {
                Side::Left => Side::Right,
                Side::Right => Side::Left,
            });
        }
        self.toggle_split(window, cx);
    }

    pub(super) fn panes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let split = self.active_panes().is_some_and(|panes| panes.is_split());
        let sides = [Side::Left, Side::Right].into_iter().take(1 + usize::from(split));
        let panes: Vec<AnyElement> = sides.filter_map(|side| self.pane(side, split, cx)).collect();
        div()
            .id("panes")
            .role(Role::Main)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(split, |panes| panes.gap(px(12.)).px(px(12.)).pb(px(10.)))
            .children(panes)
    }

    fn pane(&self, side: Side, split: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.active()?;
        let pane = self.panes.get(&(tab.id(), side))?;
        let is_active = tab.panes.active_side() == side;
        let label = match (side, is_active && split) {
            (Side::Left, false) => "window.pane.left",
            (Side::Left, true) => "window.pane.left_active",
            (Side::Right, false) => "window.pane.right",
            (Side::Right, true) => "window.pane.right_active",
        };
        let activate = cx.listener(move |this, _: &gpui::MouseDownEvent, window, cx| {
            this.activate_side(side, window, cx);
        });
        let element = div()
            .id(("pane", side as usize))
            .role(Role::Group)
            .aria_label(t(label))
            .track_focus(&pane.focus)
            .capture_any_mouse_down(activate)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .when(split, |element| element.child(self.pane_title(side, is_active, cx)))
            .child(motion::replace(
                div().flex_1().min_h_0().map(|content| match pane.shown_folder() {
                    Some(folder) => content.child(folder.clone()),
                    None if pane.shown_tool().is_some() => content.children(pane.shown_tool().map(ToolView::draw)),
                    None if pane.place == Place::Settings => content.children(pane.settings.clone()),
                    None => content.children(pane.home.clone()),
                }),
                ("shown", pane.shown),
                pane.is_deeper,
                cx,
            ));
        Some(element.into_any_element())
    }

    /// Which folder a side shows, and which one is active.
    fn pane_title(&self, side: Side, is_active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let place = self.tabs.active().and_then(|tab| tab.panes.side(side)).map(|history| &history.current().place);
        let name = place.map(|place| self.place_name(place, cx)).unwrap_or_default();
        let path = match place {
            Some(Place::Folder(folder)) => folder.to_string_lossy().into_owned(),
            _ => String::new(),
        };
        div()
            .h(px(40.))
            .mb(px(4.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(14.))
            .pr(px(5.))
            .rounded(px(11.))
            .bg(if is_active { colors.selected } else { colors.behind[1] })
            .child(
                div()
                    .flex_none()
                    .max_w(gpui::relative(0.6))
                    .truncate()
                    .font_weight(gpui::FontWeight(if is_active { 660. } else { 520. }))
                    .child(name),
            )
            .child(div().flex_1().min_w_0().truncate().text_color(colors.muted).child(path))
            .child(
                icon_button(("close-pane", side as usize), "close", t("window.pane.close"))
                    .with_size(px(20.))
                    .size(px(30.))
                    .on_click(cx.listener(move |this, _, window, cx| this.close_side(side, window, cx))),
            )
    }

    /// Sends an action to the folder of the active pane. False when it has no use for it.
    pub(super) fn folder_action(&mut self, action: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pane) = self.active_pane() else { return false };
        match pane.shown_folder().cloned() {
            Some(folder) => folder.update(cx, |folder, cx| folder.action(action, window, cx)),
            None if action == ActionId::Refresh => {
                if let Some(tool) = pane.shown_tool().cloned() {
                    tool.refresh(cx);
                }
                pane.refresh_home(cx);
                true
            }
            None => false,
        }
    }
}

/// Whether `place` is a folder around `from`.
fn is_above(place: &Place, from: &Place) -> bool {
    matches!((place, from), (Place::Folder(place), Place::Folder(from)) if from != place && from.starts_with(place))
}
