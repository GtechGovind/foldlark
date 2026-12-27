//! The list of everything the app can do, and its shortcuts.
//!
//! Menus, buttons, keys and Ctrl K all read [`ACTIONS`]. To add an action, add one line in `list.rs`.

mod list;
mod needs;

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
    /// The first thing that is missing before it can run. `None` means it can run now.
    pub fn blocked_by(&self, now: &Situation) -> Option<Needs> {
        self.needs.iter().copied().find(|need| !need.is_met(now))
    }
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
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_action_has_its_own_name_and_can_be_found() {
        let mut names = HashSet::new();
        for action in ACTIONS {
            assert!(action.name.len() > "action.".len() && action.name.starts_with("action."), "{:?}", action.id);
            assert!(names.insert(action.name), "{} is used twice", action.name);
            assert_eq!(action.id.action().id, action.id);
        }
    }

    #[test]
    fn no_two_actions_share_a_shortcut_in_the_same_place() {
        // The file list also has the shortcuts of the window, so together they must differ.
        for action in ACTIONS {
            if let Some(shortcut) = action.shortcut {
                let found = action_for(shortcut, Focus::Files).unwrap();
                assert_eq!(found.id, action.id, "{shortcut:?} is used twice");
            }
        }
        for (shortcut, id) in ALSO {
            assert_eq!(action_for(shortcut.unwrap(), Focus::Files).unwrap().id, *id, "{shortcut:?} is used twice");
        }
    }

    #[test]
    fn text_boxes_win() {
        let editing_keys = ["a", "c", "v", "x", "y", "z", "left", "right", "up", "down", "home", "end"];
        let editing_keys = editing_keys.iter().chain(&["backspace", "delete", "enter", "escape", "space", "tab"]);
        for &key in editing_keys {
            for (ctrl, shift) in [(false, false), (true, false), (false, true), (true, true)] {
                let tab_switch = key == "tab" && ctrl;
                let pressed = Shortcut { ctrl, alt: false, shift, key };
                assert!(tab_switch || action_for(pressed, Focus::TextBox).is_none(), "{pressed:?}");
            }
        }
        // No action for the window is a letter that can be typed.
        for shortcut in ACTIONS.iter().filter(|a| a.area == Area::Window).filter_map(|a| a.shortcut) {
            assert!(shortcut.ctrl || shortcut.alt || shortcut.key.starts_with('f') && shortcut.key.len() > 1);
        }
        let delete = Shortcut { ctrl: false, alt: false, shift: false, key: "delete" };
        assert_eq!(action_for(delete, Focus::Files).unwrap().id, ActionId::Delete);
        assert!(action_for(delete, Focus::Other).is_none());
        let backspace = Shortcut { key: "backspace", ..delete };
        assert_eq!(action_for(backspace, Focus::Files).unwrap().id, ActionId::GoBack);
        assert_eq!(action_for(backspace, Focus::Other).unwrap().id, ActionId::GoBack, "on Home");
        let new_tab = Shortcut { ctrl: true, key: "t", ..delete };
        assert_eq!(action_for(new_tab, Focus::TextBox).unwrap().id, ActionId::NewTab);
    }

    #[test]
    fn shortcuts_exist_on_us_german_and_indian_keyboards() {
        let named = ["left", "right", "up", "home", "pageup", "pagedown", "tab", "enter", "escape", "space", "delete"];
        for shortcut in ACTIONS.iter().filter_map(|action| action.shortcut) {
            let key = shortcut.key;
            let letter = key.len() == 1 && key.chars().all(|c| c.is_ascii_lowercase());
            let plain_sign = !shortcut.shift && matches!(key, "1" | "2" | ",");
            let function_key = key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok());
            assert!(letter || plain_sign || function_key || named.contains(&key), "{key}");
            // German and Indian keyboards type signs such as @ with AltGr, which arrives as Ctrl and Alt.
            assert!(!(shortcut.ctrl && shortcut.alt), "{key}");
        }
    }
}
