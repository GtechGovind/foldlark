//! Moves the active pane from place to place, and copes with places that are gone.

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    navigation::{History, Moves, Place, Side, TabId},
};
use backend_engine::drives::Found;
use gpui::{Context, Window};

use super::{MainWindow, opening};
use crate::app::{Backend, taskbar};

/// One step in the history of a pane.
#[derive(Clone, Debug)]
pub enum Step {
    To(Place),
    Back,
    Forward,
    Up,
    /// Several steps at once, such as from the menu of the Back button.
    Jump {
        forward: bool,
        steps: usize,
    },
}

/// A step whose folder is still loading. Its log job ends with the load.
pub struct Going {
    key: (TabId, Side),
    job: Job,
}

/// Where to go when a folder does not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// The nearest folder above it that does, for the history.
    Nearest,
    /// Home, for a folder in the command that started the app.
    Home,
    /// Like [`Self::Nearest`], but a tab that comes back stays at a drive that is only not there now.
    Restored,
}

impl MainWindow {
    pub(super) fn go_to(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let from_history = !matches!(step, Step::To(_));
        let Some(key) = self.active_key() else { return };
        self.remember_positions(key.0, cx);
        let Some(tab) = self.tabs.active_mut() else { return };
        let history = tab.panes.active_mut();
        let before = history.current().place.clone();
        match step {
            Step::To(place) => history.go(place),
            Step::Back => _ = history.back(),
            Step::Forward => _ = history.forward(),
            Step::Up => _ = history.up(),
            Step::Jump { forward, steps } => _ = history.jump(forward, steps),
        }
        // Home may have been switched off since then.
        if history.current().place == Place::Home {
            history.replace(opening::home(cx));
        }
        let place = history.current().place.clone();
        if place == before {
            return;
        }
        let job = Job::start(events::NAV_GO);
        if let (Place::Folder(folder), false) = (&place, from_history) {
            taskbar::opened(folder, cx);
        }
        self.show_place(key, window, cx);
        self.going = Some(Going { key, job });
        self.end_going(cx);
        if from_history {
            self.check_place(Missing::Nearest, window, cx);
        }
    }

    /// The panes of this tab changed places.
    pub(super) fn move_going(&mut self, id: TabId, moves: &Moves) {
        if let Some(going) = self.going.as_mut().filter(|going| going.key.0 == id)
            && let Some((_, to)) = moves.iter().find(|(from, _)| *from == going.key.1)
        {
            going.key.1 = *to;
        }
    }

    /// Keeps the scroll and selection of a tab's panes for when they are shown again.
    pub(super) fn remember_positions(&mut self, id: TabId, cx: &mut Context<Self>) {
        for key in self.keys_of(id) {
            if let Some((scroll, selection)) = self.panes.get(&key).and_then(|pane| pane.position(cx)) {
                self.change_history(key, |history| history.leave(scroll, selection));
            }
        }
    }

    /// Every pane of a tab.
    pub(super) fn keys_of(&self, id: TabId) -> Vec<(TabId, Side)> {
        self.tabs.get(id).map(|tab| tab.panes.sides().map(|side| (id, side)).collect()).unwrap_or_default()
    }

    /// Changes the history of one pane, also when another one is active.
    fn change_history(&mut self, key: (TabId, Side), change: impl FnOnce(&mut History)) {
        if let Some(history) = self.tabs.get_mut(key.0).and_then(|tab| tab.panes.side_mut(key.1)) {
            change(history);
        }
    }

    /// Ends the log job once the folder is loaded. Called whenever a pane changes.
    pub(super) fn end_going(&mut self, cx: &mut Context<Self>) {
        let is_loading = |going: &Going| self.panes.get(&going.key).is_some_and(|pane| pane.facts(cx).is_loading);
        if self.going.as_ref().is_some_and(|going| !is_loading(going))
            && let Some(going) = self.going.take()
        {
            going.job.done(None);
        }
    }

    /// Finds out whether the active pane's folder exists, and goes elsewhere when it does not.
    pub(super) fn check_place(&mut self, missing: Missing, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.active_key() {
            self.check_pane(key, missing, window, cx);
        }
    }

    pub(super) fn check_pane(
        &mut self,
        key: (TabId, Side),
        missing: Missing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Place::Folder(folder)) = self.place_of(key).cloned() else { return };
        // Without a thread the pane itself says that the folder is gone.
        let Ok(look) = Backend::engine(cx).drives.look(vec![folder]) else { return };
        let check = cx.spawn_in(window, async move |this, cx| {
            let Some((folder, found)) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                // The user may have gone on already.
                if this.place_of(key) == Some(&Place::Folder(folder.clone())) {
                    this.place_checked(key, folder, found, missing, window, cx);
                }
            });
        });
        if let Some(pane) = self.panes.get_mut(&key) {
            pane.check = Some(check);
        }
    }

    fn place_checked(
        &mut self,
        key: (TabId, Side),
        folder: ItemPath,
        found: Found,
        missing: Missing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (place, file, message) = match (found, missing) {
            (Found::Folder, Missing::Home) => return taskbar::opened(&folder, cx),
            (Found::Folder, _) => return,
            (Found::Gone { nearest: None }, Missing::Restored) => return,
            // The app was started with a file: show where it is.
            (Found::File | Found::Packed, _) => {
                let name = folder.file_name().map(|name| name.to_string_lossy().into_owned());
                (folder.parent().map(|parent| Place::Folder(parent.to_owned())), name, None)
            }
            (Found::Gone { .. }, Missing::Home) => match opening::home(cx) {
                Place::Home => (None, None, Some("window.start_folder_missing")),
                other => (Some(other), None, Some("window.start_folder_missing.no_home")),
            },
            (Found::Gone { nearest }, _) => (nearest.map(Place::Folder), None, Some("window.folder_missing")),
        };
        self.change_history(key, |history| history.replace(place.unwrap_or_else(|| opening::home(cx))));
        self.show_place(key, window, cx);
        if let (Some(name), Some(view)) = (file, self.panes.get(&key).and_then(|pane| pane.folder.clone())) {
            view.update(cx, |view, cx| view.select_name(name, false, cx));
        }
        if let Some(message) = message {
            self.tell(message, window, cx);
        }
    }

    pub(super) fn place_of(&self, key: (TabId, Side)) -> Option<&Place> {
        Some(&self.tabs.get(key.0)?.panes.side(key.1)?.current().place)
    }

    /// Goes to the folder that holds `item`, and selects it there.
    pub(super) fn reveal(&mut self, item: &ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(folder), Some(name)) = (item.parent(), item.file_name()) else {
            return self.go_to(Step::To(Place::Folder(item.clone())), window, cx);
        };
        self.go_to(Step::To(Place::Folder(folder.to_owned())), window, cx);
        let name = name.to_string_lossy().into_owned();
        if let Some(view) = self.active_pane().and_then(|pane| pane.folder.clone()) {
            view.update(cx, |view, cx| view.select_name(name, false, cx));
        }
    }
}
