//! The keys in use, for shortcuts and for every text that names them.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, KeyMap},
    settings::{Backspace, Settings},
};
use gpui::{App, Global};

use super::text;

struct InUse(Rc<KeyMap>);

impl Global for InUse {}

/// Call it at the start and after each change of the settings.
pub fn set(settings: &Settings, cx: &mut App) {
    cx.set_global(InUse(Rc::new(map_of(settings))));
}

pub fn map_of(settings: &Settings) -> KeyMap {
    KeyMap::new(&settings.keys, settings.key_set, settings.backspace == Backspace::Up)
}

/// The keys of every action now.
pub fn keys(cx: &App) -> Rc<KeyMap> {
    cx.try_global::<InUse>().map_or_else(Rc::default, |keys| keys.0.clone())
}

/// The keys to show beside an action, such as "Ctrl T". `None` when it has none.
pub fn text_of(id: ActionId, cx: &App) -> Option<String> {
    keys(cx).of(id).next().map(text::shortcut)
}
