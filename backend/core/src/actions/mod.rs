//! The list of everything the app can do, and its shortcuts.
//!
//! Menus, buttons, keys and Ctrl K all read [`ACTIONS`]. To add an action, add one line in `list.rs`.

mod key_sets;
mod keys;
mod list;
mod needs;
pub mod own;

pub use key_sets::KeySet;
pub use keys::{Found, KeyMap, Keys, Press, UserKeys};
pub use list::{ACTIONS, ActionId};
pub use needs::{Needs, Situation};

/// One thing the app can do.
#[derive(Debug)]
pub struct Action {
    pub id: ActionId,
    /// The key of its text in `assets/languages`.
    pub name: &'static str,
    /// Its usual keys. The ones in use are in [`KeyMap`].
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

    /// Its name in the settings file, such as "new_tab".
    pub fn name(self) -> &'static str {
        let name = self.action().name;
        name.strip_prefix("action.").unwrap_or(name)
    }

    /// The action with this name in the settings file.
    pub fn named(name: &str) -> Option<Self> {
        ACTIONS.iter().map(|action| action.id).find(|id| id.name() == name)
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

#[cfg(test)]
#[path = "../../tests/unit/actions.rs"]
mod tests;
