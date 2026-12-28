//! The list of everything the app can do, and its shortcuts.
//!
//! Menus, buttons, keys and Ctrl K all read [`ACTIONS`]. To add an action, add one line in `list.rs`.

mod list;
mod needs;
pub mod own;

use list::ALSO;
pub use list::{ACTIONS, ActionId};
pub use needs::{Needs, Situation};

/// One thing the app can do.
#[derive(Debug)]
pub struct Action {
    pub id: ActionId,
    /// The key of its text in `assets/languages`.
    pub name: &'static str,
    pub shortcut: Option<Shortcut<'static>>,
    pub area: Area,
    /// What must be true before it can run.
    pub needs: &'static [Needs],
}

/// Where a shortcut works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// Everywhere in the window, also while typing in a text box.
    Window,
    /// Only while the file list has the keyboard.
    Files,
}

/// What has the keyboard now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Files,
    TextBox,
    /// The sidebar, the toolbar and everything else.
    Other,
}

/// A key with the keys held down. Letters are small, and other keys are named as in GPUI: "f5", "left".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut<'a> {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: &'a str,
}

impl ActionId {
    /// The action with this id.
    pub fn action(self) -> &'static Action {
        // The list makes the ids and the table together, so they are always in the same order.
        &ACTIONS[self as usize]
    }
}

impl Action {
    /// Its name in a terminal, such as "copy_path".
    pub fn short_name(&self) -> &'static str {
        self.name.trim_start_matches("action.")
    }

    /// The first thing that is missing before it can run. `None` means it can run now.
    pub fn blocked_by(&self, now: &Situation) -> Option<Needs> {
        self.needs.iter().copied().find(|need| !need.is_met(now))
    }
}

/// The action that people and scripts call `name`, such as "copy_path" or "copy-path".
pub fn action_named(name: &str) -> Option<&'static Action> {
    let name = name.replace('-', "_").to_ascii_lowercase();
    ACTIONS.iter().find(|action| action.short_name() == name)
}

/// Every shortcut of an action, the one to show first at the start.
pub fn shortcuts(id: ActionId) -> impl Iterator<Item = Shortcut<'static>> {
    let also = ALSO.iter().filter(move |(_, action)| *action == id).filter_map(|(shortcut, _)| *shortcut);
    id.action().shortcut.into_iter().chain(also)
}

/// The action for a pressed key. `None` leaves the key to whatever has the keyboard.
pub fn action_for(pressed: Shortcut, focus: Focus) -> Option<&'static Action> {
    ACTIONS
        .iter()
        .filter(|action| action.area == Area::Window || focus == Focus::Files)
        .find(|action| action.shortcut == Some(pressed))
        .or_else(|| {
            let also = ALSO.iter().filter(|_| focus != Focus::TextBox).find(|(shortcut, _)| *shortcut == Some(pressed));
            also.map(|(_, id)| id.action())
        })
}

#[cfg(test)]
#[path = "../../tests/unit/actions.rs"]
mod tests;
