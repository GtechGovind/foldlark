//! One or two panes, each with a folder or Home.

use backend_core::{
    actions::ActionId,
    items::SavedSelection,
    navigation::{Moves, Panes, Place, Side, TabId},
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{Sizable, tooltip::Tooltip};

use super::{MainWindow, words::place_name};
use crate::{
    files::{FolderFacts, FolderView},
    home::HomeView,
    settings::SettingsView,
    ui::{controls::icon_button, icons::icon, motion, text::t, theme::colors},
};

/// What one side of a tab shows. The views are made when first needed and then kept.
pub struct Pane {
    /// Around the view, so we can tell which pane has the keyboard.
    pub focus: FocusHandle,
    pub folder: Option<Entity<FolderView>>,
    home: Option<Entity<HomeView>>,
    settings: Option<Entity<SettingsView>>,
    /// Which of the three is on screen.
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
            place: Place::Home,
            check: None,
            shown: 0,
            is_deeper: true,
            observed: None,
        }
    }

    /// The folder on screen, `None` on Home.
    pub fn shown_folder(&self) -> Option<&Entity<FolderView>> {
        self.folder.as_ref().filter(|_| !matches!(self.place, Place::Home | Place::Settings))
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
        let (id, sides) = (tab.id(), tab.panes.sides().collect::<Vec<_>>());
        if let Some(at) = self.tabs.all().iter().position(|tab| tab.id() == id) {
            self.tab_strip.scroll_to_item(at);
        }
        for side in sides {
            if !self.panes.contains_key(&(id, side)) {
                self.show_place((id, side), window, cx);
            }
        }
        self.check_restored(window, cx);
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
        } else if pane.place == Place::Home {
            match &pane.home {
                Some(home) => home.update(cx, HomeView::refresh),
                None => pane.home = Some(cx.new(|cx| HomeView::new(run, window, cx))),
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
        if let Some(tab) = self.tabs.active() {
            let (id, is_split) = (tab.id(), tab.panes.is_split());
            for side in tab.panes.sides() {
                if let Some(folder) = self.panes.get(&(id, side)).and_then(|pane| pane.folder.as_ref()) {
                    folder.update(cx, |folder, cx| folder.set_split(is_split, cx));
                }
            }
        }
        if let Some(panes) = self.active_panes() {
            window.set_window_title(&place_name(&panes.active().current().place, &self.sidebar.drives));
        }
        // The sheets behind are others now. Their folders are read again when they are opened.
        self.close_fan(cx);
        self.details_follow(window, cx);
        self.follow_tree(cx);
        self.follow_in_terminal(cx);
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

    /// The active pane and the other one change places, and everything about them goes along.
    pub(super) fn swap_sides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_grid(Panes::swap, window, cx);
    }

    /// Opens a pane beside the first, or keeps only the active side.
    pub(super) fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_grid(Panes::toggle_split, window, cx);
    }

    /// Opens a pane below the active one, or keeps only the active one of these two.
    pub(super) fn toggle_split_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_grid(Panes::toggle_split_down, window, cx);
    }

    /// Changes which panes the active tab has, and where. Their views go with them.
    fn change_grid(&mut self, change: impl FnOnce(&mut Panes) -> Moves, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active_mut() else { return };
        let (id, before) = (tab.id(), tab.panes.sides().collect::<Vec<_>>());
        let moves = change(&mut tab.panes);
        if moves.is_empty() {
            return;
        }
        let mut old: Vec<_> =
            before.into_iter().filter_map(|side| Some((side, self.panes.remove(&(id, side))?))).collect();
        for (from, to) in &moves {
            if let Some(at) = old.iter().position(|(side, _)| side == from) {
                self.panes.insert((id, *to), old.remove(at).1);
            }
        }
        self.move_going(id, &moves);
        self.show_tab(window, cx);
    }

    pub(super) fn panes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let sides: Vec<Side> = self.active_panes().map(|panes| panes.sides().collect()).unwrap_or_default();
        let split = sides.len() > 1;
        let mut column = |top: Side, below: Side| {
            let there = [top, below].into_iter().filter(|side| sides.contains(side));
            let panes: Vec<AnyElement> = there.filter_map(|side| self.pane(side, split, cx)).collect();
            let column = div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(px(10.)).children(panes);
            sides.contains(&top).then_some(column)
        };
        let columns = [column(Side::Left, Side::LowerLeft), column(Side::Right, Side::LowerRight)];
        div()
            .id("panes")
            .role(Role::Main)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(split, |panes| panes.gap(px(12.)).px(px(12.)).pb(px(10.)))
            .children(columns.into_iter().flatten())
    }

    fn pane(&self, side: Side, split: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.active()?;
        let pane = self.panes.get(&(tab.id(), side))?;
        let is_active = tab.panes.active_side() == side;
        let label = match (side, is_active && split) {
            (Side::Left, false) => "window.pane.left",
            (Side::Left, true) => "window.pane.left_active",
            (Side::LowerLeft, false) => "window.pane.lower_left",
            (Side::LowerLeft, true) => "window.pane.lower_left_active",
            (Side::Right, false) => "window.pane.right",
            (Side::Right, true) => "window.pane.right_active",
            (Side::LowerRight, false) => "window.pane.lower_right",
            (Side::LowerRight, true) => "window.pane.lower_right_active",
        };
        let activate = cx.listener(move |this, _: &gpui::MouseDownEvent, window, cx| {
            this.activate_side(side, window, cx);
        });
        let element = div()
            .id(("pane", side as usize))
            .debug_selector(move || format!("pane-{side:?}"))
            .role(Role::Group)
            .aria_label(t(label))
            .track_focus(&pane.focus)
            .capture_any_mouse_down(activate)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .when(split, |element| element.child(self.pane_title(side, is_active, cx)))
            .child(motion::replace(
                div().flex_1().min_h_0().map(|content| match pane.shown_folder() {
                    Some(folder) => content.child(folder.clone()),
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
        let name = place.map(|place| place_name(place, &self.sidebar.drives)).unwrap_or_default();
        let path = match place {
            Some(Place::Folder(folder)) => folder.to_string_lossy().into_owned(),
            _ => String::new(),
        };
        // With two panes it is plain which one the other is.
        let panes = self.active_panes().filter(|panes| panes.count() > 2);
        let is_target = panes.is_some_and(|panes| panes.other_side() == side);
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
            .children(is_target.then(|| {
                div()
                    .id(("target-pane", side as usize))
                    .role(Role::Image)
                    .aria_label(t("window.pane.target"))
                    .tooltip(|window, cx| Tooltip::new(t("window.pane.target")).build(window, cx))
                    .flex_none()
                    .child(icon("copy", px(18.)).text_color(colors.muted))
            }))
            .child(
                icon_button(("close-pane", side as usize), "close", t("window.pane.close"))
                    .debug_selector(move || format!("close-{side:?}"))
                    .with_size(px(20.))
                    .size(px(30.))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.change_grid(|panes| panes.close(side), window, cx)),
                    ),
            )
    }

    /// Sends an action to the folder of the active pane. False when it has no use for it.
    pub(super) fn folder_action(&mut self, action: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pane) = self.active_pane() else { return false };
        match pane.shown_folder().cloned() {
            Some(folder) => folder.update(cx, |folder, cx| folder.action(action, window, cx)),
            None if action == ActionId::Refresh => {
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

#[cfg(test)]
#[path = "../../tests/unit/window/pane.rs"]
mod tests;
