//! What other programs and the command in a terminal ask of the window used last.

use std::path::Path;

use backend_core::{
    actions::{ActionId, Needs},
    items::ItemPath,
    logs::Job,
    navigation::{Place, Tabs},
    settings::OpensIn,
};
use backend_engine::instance::Where;
use gpui::{App, Context, Window};
use gpui_component::WindowExt;

use super::{
    MainWindow,
    going::{Missing, Step},
    opening::{is_coming, open_with, windows},
    pane::Pane,
};
use crate::app::Backend;

/// Opens a folder in the window used last or in one of its own, and selects `item` in it. Without a `place`
/// the user's setting counts. `start` is the start-up job, ended by the first frame of a new window.
pub fn open_from_outside(folder: ItemPath, item: Option<ItemPath>, place: Option<Where>, start: Job, cx: &mut App) {
    let wanted = place.unwrap_or_else(|| match Backend::engine(cx).settings.read(|settings| settings.from_outside) {
        OpensIn::Tab => Where::Tab,
        OpensIn::Window => Where::Window,
    });
    let place = Place::Folder(folder);
    for (handle, view) in windows(cx).into_iter().filter(|_| wanted != Where::Window) {
        let opened = handle.update(cx, |_, window, cx| {
            view.update(cx, |this, cx| {
                // The settings have a tab of their own.
                let is_settings = this.current().is_some_and(|(_, place)| place == Place::Settings);
                if wanted == Where::OtherPane && !is_settings {
                    this.open_beside(place.clone(), window, cx);
                } else {
                    this.tabs.open(place.clone(), true);
                    this.show_tab(window, cx);
                }
                this.check_place(Missing::Home, window, cx);
                if let Some(item) = &item {
                    this.reveal_only(item, window, cx);
                }
                window.activate_window();
            })
        });
        if opened.is_ok_and(|opened| opened.is_ok()) {
            return start.done(None);
        }
    }
    open_with(Tabs::new(place), Some(start), None, item, cx).detach();
}

/// Shows a place that is no folder in the window used last, or in a new one when there is none.
pub fn go_from_outside(place: Place, start: Job, cx: &mut App) {
    for (handle, view) in windows(cx) {
        let opened = handle.update(cx, |_, window, cx| {
            view.update(cx, |this, cx| {
                this.tabs.open(place.clone(), true);
                this.show_tab(window, cx);
                window.activate_window();
            })
        });
        if opened.is_ok_and(|opened| opened.is_ok()) {
            return start.done(None);
        }
    }
    open_with(Tabs::new(place), Some(start), None, None, cx).detach();
}

/// Selects this item of the folder that was just opened. Its name came later than the folder.
pub fn select_from_outside(item: &ItemPath, cx: &mut App) {
    if let Some((handle, view)) = windows(cx).first().cloned() {
        // A window that is closing has nothing to select.
        let _ = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.reveal(item, window, cx)));
    }
}

/// Whether the window used last can run this action now. If not, a short fixed reason.
///
/// With `on` it can only when exactly this item is selected.
pub fn can_run_from_outside(action: ActionId, on: Option<&Path>, cx: &mut App) -> Result<(), &'static str> {
    if is_coming(cx) {
        return Err("loading");
    }
    let (handle, view) = windows(cx).first().cloned().ok_or("no_window")?;
    let checked = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.can_run(action, on, window, cx)));
    // A window that is closing counts as none.
    checked.ok().and_then(Result::ok).unwrap_or(Err("no_window"))
}

/// Runs an action as its shortcut would, with the same questions. The window comes to the front, because it
/// may have to ask or to show something.
pub fn run_from_outside(action: ActionId, cx: &mut App) {
    if let Some((handle, view)) = windows(cx).first().cloned() {
        // A window that is closing has nothing to run it on.
        let _ = handle.update(cx, |_, window, cx| {
            window.activate_window();
            view.update(cx, |this, cx| this.run_action(action, window, cx))
        });
    }
}

impl MainWindow {
    fn open_beside(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active_panes().is_some_and(|panes| panes.is_split()) {
            self.toggle_split(window, cx);
        }
        self.switch_side(window, cx);
        self.go_to(Step::To(place), window, cx);
    }

    /// Selects this item of the folder that was just opened. When it is not there, nothing stays selected,
    /// so that an action never meets another item.
    fn reveal_only(&mut self, item: &ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal(item, window, cx);
        if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
            folder.update(cx, |folder, cx| folder.action(ActionId::ClearSelection, window, cx));
        }
    }

    fn can_run(
        &self,
        action: ActionId,
        on: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        // As for keys: a question must be answered first.
        if window.has_active_dialog(cx) {
            return Err("question_open");
        }
        // What the command before this one opened may still be on its way.
        if self.active_pane().is_some_and(|pane| pane.facts(cx).is_loading) {
            return Err("loading");
        }
        if on.is_some_and(|item| !matches!(&self.selected(cx)[..], [selected] if is_same(selected, item))) {
            return Err("not_selected");
        }
        let needs = action.action().needs;
        let now = self.situation(needs.contains(&Needs::Clipboard), cx);
        action.action().blocked_by(&now).map_or(Ok(()), |needs| Err(needs.code()))
    }
}

/// Windows does not look at capital letters in paths, and a typed path may differ in them.
fn is_same(one: &Path, other: &Path) -> bool {
    one == other || one.to_string_lossy().to_lowercase() == other.to_string_lossy().to_lowercase()
}
