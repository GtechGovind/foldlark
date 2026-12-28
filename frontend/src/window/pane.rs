//! What the panes of a tab show, each a folder, Home or the settings.

use backend_core::{
    actions::ActionId,
    items::SavedSelection,
    navigation::{Moves, Panes, Place, Side, TabId},
};
use backend_engine::{drives::Drive, operations::Task as Work};
use gpui::{App, AppContext, Context, Entity, FocusHandle, Subscription, Task, Window};

use super::MainWindow;
use crate::{
    files::{FolderFacts, FolderView},
    home::HomeView,
    settings::SettingsView,
    tools::PanePage,
};

/// What one side of a tab shows. The views are made when first needed and then kept.
pub struct Pane {
    /// Around the view, so we can tell which pane has the keyboard.
    pub focus: FocusHandle,
    pub folder: Option<Entity<FolderView>>,
    pub(super) home: Option<Entity<HomeView>>,
    pub(super) settings: Option<Entity<SettingsView>>,
    tool: Option<PanePage>,
    /// Which of these is on screen.
    pub(super) place: Place,
    /// Looks whether the folder exists. Dropping it cancels the look.
    pub check: Option<Task<()>>,
    /// Counts the places shown, so that each one comes in once.
    pub(super) shown: usize,
    /// Whether the last step led into a folder of the one before, and not up or back.
    pub(super) is_deeper: bool,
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
    pub fn shown_tool(&self) -> Option<&PanePage> {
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
        // Going back finds a page about files as it was. The others show how things are now.
        pane.tool = pane.tool.take().filter(PanePage::stays);
        if pane.place == Place::Settings {
            pane.settings.get_or_insert_with(|| cx.new(|cx| SettingsView::new(run, window, cx)));
        } else if let Place::Tool(tool) = &pane.place {
            if pane.tool.as_ref().is_none_or(|view| view.tool() != tool) {
                pane.tool = Some(PanePage::new(tool.clone(), run, cx));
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
        if let Some(tab) = self.tabs.active() {
            let (id, is_split) = (tab.id(), tab.panes.is_split());
            for side in tab.panes.sides() {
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
        self.follow_tree(cx);
        self.follow_in_terminal(cx);
        cx.notify();
    }

    fn folder_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_going(cx);
        self.details_follow(window, cx);
        // Now it is known whether this is an archive.
        self.follow_in_terminal(cx);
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
        if let Some(tool) = self.cover().cloned() {
            return tool.focus(window, cx);
        }
        let Some(pane) = self.active_pane() else { return };
        pane.focus.focus(window, cx);
        if let Some(folder) = pane.shown_folder().cloned() {
            folder.update(cx, |folder, cx| folder.focus(window, cx));
        } else if let Some(tool) = pane.shown_tool().cloned() {
            tool.focus(window, cx);
        }
    }

    pub(super) fn activate_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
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
    pub(super) fn change_grid(
        &mut self,
        change: impl FnOnce(&mut Panes) -> Moves,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

#[cfg(test)]
#[path = "../../tests/unit/window/pane.rs"]
mod tests;
