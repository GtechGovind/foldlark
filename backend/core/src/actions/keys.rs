//! Which keys run which action: the usual ones, and those the user chose instead.

use std::{collections::BTreeMap, fmt};

use super::{
    ACTIONS, ActionId,
    Area::Window,
    Focus, KeySet, Shortcut,
    list::{ALSO, BACKSPACE},
};

/// The user's own keys, as the settings file has them: the name of an action without "action.", and its keys.
/// An action that is not in it has the usual ones. An empty list means none.
pub type UserKeys = BTreeMap<String, Vec<String>>;

/// More only comes from a file that is not ours.
const LONGEST_NAME: usize = 20;
/// Keys that move in a text, or change it, with or without Ctrl.
const EDITING: [&str; 18] = [
    "a",
    "c",
    "v",
    "x",
    "y",
    "z",
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "backspace",
    "delete",
    "enter",
    "escape",
    "space",
    "insert",
];

/// One key with the keys held down. Letters are small, and other keys are named as in GPUI: "f5", "left".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

/// One press, or two after each other. Written as "ctrl+shift+p" or "ctrl+k ctrl+s".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    pub first: Press,
    pub then: Option<Press>,
}

/// What a press means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Action(ActionId),
    /// The first of two presses.
    Waits,
    /// It is for whatever has the keyboard.
    Nothing,
}

/// The keys of every action. No press in it means two things.
#[derive(Clone, Debug)]
pub struct KeyMap {
    keys: Vec<(Keys, ActionId)>,
    set: KeySet,
    /// What Backspace does has a setting of its own. `None` when the user gave the key to an action.
    backspace: Option<(Keys, ActionId)>,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self::new(&UserKeys::new(), KeySet::default(), false)
    }
}

impl KeyMap {
    /// What cannot be read in `user` is left out. When two actions want the same keys, the user's choice wins.
    pub fn new(user: &UserKeys, set: KeySet, backspace_goes_up: bool) -> Self {
        let mut map = Self { keys: Vec::new(), set, backspace: None };
        for action in ACTIONS {
            let chosen = user.get(action.id.name()).into_iter().flatten();
            chosen.filter_map(|keys| Keys::parse(keys)).for_each(|keys| map.add(keys, action.id));
        }
        let others: Vec<_> =
            ACTIONS.iter().map(|action| action.id).filter(|id| !user.contains_key(id.name())).collect();
        // The lines of the set come first, so they win over our own keys.
        let (in_set, usual_ones): (Vec<ActionId>, Vec<_>) = others.into_iter().partition(|id| set.keys(*id).is_some());
        for id in in_set.into_iter().chain(usual_ones) {
            usual(id, set).into_iter().for_each(|keys| map.add(keys, id));
        }
        let backspace = Keys::from(BACKSPACE);
        if map.owners(&backspace).next().is_none() {
            map.backspace = Some((backspace, if backspace_goes_up { ActionId::GoUp } else { ActionId::GoBack }));
        }
        map
    }

    fn add(&mut self, keys: Keys, id: ActionId) {
        if self.owners(&keys).next().is_none() {
            self.keys.push((keys, id));
        }
    }

    /// The actions that have these keys, or keys that cannot be told apart from them.
    pub fn owners(&self, keys: &Keys) -> impl Iterator<Item = ActionId> {
        self.all().filter(|(other, _)| other.clashes_with(keys)).map(|(_, id)| *id)
    }

    fn all(&self) -> impl Iterator<Item = &(Keys, ActionId)> {
        self.keys.iter().chain(&self.backspace)
    }

    /// Every way to reach an action by key, the one to show first at the start.
    pub fn of(&self, id: ActionId) -> impl Iterator<Item = &Keys> {
        self.all().filter(move |(_, other)| *other == id).map(|(keys, _)| keys)
    }

    /// What `now` does, after `before` when that was the first of two presses.
    pub fn find(&self, before: Option<&Press>, now: &Press, focus: Focus) -> Found {
        let works = |id: ActionId| id.action().area == Window || focus == Focus::Files;
        // A text box sees the first press before we do. The second is not meant for it any more.
        if before.is_none() && focus == Focus::TextBox && now.is_for_text() {
            return Found::Nothing;
        }
        let mut found = Found::Nothing;
        for (keys, id) in self.all().filter(|(_, id)| works(*id)) {
            match (before, &keys.then) {
                (None, None) if keys.first == *now => return Found::Action(*id),
                (Some(before), Some(then)) if keys.first == *before && then == now => return Found::Action(*id),
                (None, Some(_)) if keys.first == *now => found = Found::Waits,
                _ => {}
            }
        }
        found
    }

    /// Writes into `user` that `id` has these keys from now on, and no other action. `None` takes all keys from it.
    pub fn give(&self, user: &mut UserKeys, id: ActionId, keys: Option<Keys>) {
        let is_taken = |own: &Keys| keys.as_ref().is_some_and(|keys| keys.clashes_with(own));
        for (_, other) in self.keys.iter().filter(|(own, other)| *other != id && is_taken(own)) {
            let left = self.keys.iter().filter(|(own, owner)| owner == other && !is_taken(own));
            self.write(user, *other, left.map(|(own, _)| own.clone()).collect());
        }
        self.write(user, id, keys.into_iter().collect());
    }

    /// An action with its usual keys needs no line in the file.
    fn write(&self, user: &mut UserKeys, id: ActionId, keys: Vec<Keys>) {
        if usual(id, self.set) == keys {
            user.remove(id.name());
        } else {
            user.insert(id.name().into(), keys.iter().map(Keys::to_string).collect());
        }
    }
}

/// The keys an action has until the user changes them, without Backspace.
fn usual(id: ActionId, set: KeySet) -> Vec<Keys> {
    if let Some(keys) = set.keys(id) {
        return keys.iter().filter_map(|keys| Keys::parse(keys)).collect();
    }
    let also = ALSO.iter().filter(move |(_, action)| *action == id).filter_map(|(shortcut, _)| *shortcut);
    id.action().shortcut.into_iter().chain(also).map(Keys::from).collect()
}

impl Keys {
    /// Reads "ctrl+k ctrl+s". `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        let mut presses = text.split_whitespace().map(Press::parse);
        let keys = Self { first: presses.next()??, then: presses.next().map_or(Some(None), |then| then.map(Some))? };
        presses.next().is_none().then_some(keys)
    }

    /// One is the start of the other, so a press could mean both.
    pub fn clashes_with(&self, other: &Self) -> bool {
        self.first == other.first && (self.then.is_none() || other.then.is_none() || self.then == other.then)
    }

    pub fn presses(&self) -> impl Iterator<Item = &Press> {
        std::iter::once(&self.first).chain(&self.then)
    }
}

impl From<Shortcut<'_>> for Keys {
    fn from(Shortcut { ctrl, alt, shift, key }: Shortcut) -> Self {
        Self { first: Press { ctrl, alt, shift, key: key.into() }, then: None }
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, text: &mut fmt::Formatter) -> fmt::Result {
        for (at, press) in self.presses().enumerate() {
            text.write_str(if at == 0 { "" } else { " " })?;
            for (held, name) in [(press.ctrl, "ctrl+"), (press.alt, "alt+"), (press.shift, "shift+")] {
                text.write_str(if held { name } else { "" })?;
            }
            text.write_str(&press.key)?;
        }
        Ok(())
    }
}

impl Press {
    fn parse(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
        let mut press = Self { ctrl: false, alt: false, shift: false, key: String::new() };
        let mut rest = text.as_str();
        loop {
            // What follows may be the plus key itself, as in "ctrl++".
            let (held, name) = match rest.split_once('+') {
                Some(("ctrl", name)) => (&mut press.ctrl, name),
                Some(("alt", name)) => (&mut press.alt, name),
                Some(("shift", name)) => (&mut press.shift, name),
                _ => break,
            };
            (*held, rest) = (true, name);
        }
        let is_key = !rest.is_empty() && rest.len() <= LONGEST_NAME && !rest.contains(char::is_control);
        press.key = rest.into();
        // Only one sign, or a name such as "pageup".
        let is_name = rest.chars().count() == 1 || rest.chars().all(|sign| sign.is_ascii_alphanumeric());
        let is_held_key = matches!(rest, "ctrl" | "control" | "alt" | "shift");
        (is_key && is_name && !is_held_key).then_some(press)
    }

    /// Whether a text box uses this press itself.
    fn is_for_text(&self) -> bool {
        let is_function = self.key.strip_prefix('f').is_some_and(|number| number.parse::<u8>().is_ok());
        match (self.ctrl, self.alt) {
            (_, true) => false,
            (true, false) => EDITING.contains(&self.key.as_str()),
            (false, false) => !is_function,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/actions/keys.rs"]
mod tests;
