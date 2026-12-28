//! The page "Shortcuts": the keys of every action, and changing them by pressing the new ones.

use std::time::{Duration, Instant};

use backend_core::actions::{ACTIONS, Action, ActionId, Area, KeyMap, KeySet, Keys, Press};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, InputPreference, InteractiveElement, IntoElement, KeystrokeEvent,
    ParentElement, Role, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};

use super::{
    SettingsView,
    controls::{button, caps},
    draw::row,
    options::{Control::*, Group, Page, Part, Pick, Setting},
};
use crate::ui::{
    controls::pressable,
    keys::map_of,
    text::{shortcut, t, t_with},
    theme::{colors, letters},
};

pub const PAGE: Page = Page {
    title: "settings.shortcuts",
    icon: "keyboard",
    columns: [
        &[Group {
            title: "settings.help.files",
            rows: &[Setting { label: "settings.keys.files", control: Part(Part::Keys(Area::Files)) }],
        }],
        &[
            Group {
                title: "settings.all_shortcuts",
                rows: &[
                    Setting {
                        label: "settings.key_set",
                        control: List(&[
                            Pick {
                                label: "settings.key_set.undofold",
                                is_chosen: |now| now.key_set == KeySet::Undofold,
                                choose: |new| new.key_set = KeySet::Undofold,
                            },
                            Pick {
                                label: "settings.key_set.file_explorer",
                                is_chosen: |now| now.key_set == KeySet::FileExplorer,
                                choose: |new| new.key_set = KeySet::FileExplorer,
                            },
                            Pick {
                                label: "settings.key_set.total_commander",
                                is_chosen: |now| now.key_set == KeySet::TotalCommander,
                                choose: |new| new.key_set = KeySet::TotalCommander,
                            },
                            Pick {
                                label: "settings.key_set.finder",
                                is_chosen: |now| now.key_set == KeySet::Finder,
                                choose: |new| new.key_set = KeySet::Finder,
                            },
                            Pick {
                                label: "settings.key_set.vim",
                                is_chosen: |now| now.key_set == KeySet::Vim,
                                choose: |new| new.key_set = KeySet::Vim,
                            },
                        ]),
                    },
                    Setting { label: "settings.keys.reset", control: Part(Part::ResetKeys) },
                ],
            },
            Group {
                title: "settings.help.window",
                rows: &[Setting { label: "settings.keys.window", control: Part(Part::Keys(Area::Window)) }],
            },
        ],
    ],
};

/// Two keys pressed within this time belong together, such as Ctrl K, Ctrl S. A later one corrects the first.
const TOGETHER: Duration = Duration::from_secs(1);

/// The action that gets new keys right now.
pub struct NewKeys {
    action: ActionId,
    pressed: Option<Keys>,
    pressed_at: Instant,
    focus: FocusHandle,
    /// Hears every key before anything else does, also Tab and Enter.
    _heard: Subscription,
    _left: Subscription,
}

/// The keys after one more press, which came `after` the one before.
fn joined(before: Option<Keys>, after: Duration, press: Press) -> Keys {
    match before {
        // The second of two. A third one starts again.
        Some(Keys { first, then: None }) if after < TOGETHER => Keys { first, then: Some(press) },
        _ => Keys { first: press, then: None },
    }
}

/// Says which other actions lose `keys` when `action` gets them. The start of two presses may take several.
fn taken_from(map: &KeyMap, keys: &Keys, action: ActionId) -> Option<String> {
    let mut owners: Vec<_> = map.owners(keys).filter(|owner| *owner != action).collect();
    // One action may have several of them.
    owners.sort_unstable_by_key(|owner| *owner as usize);
    owners.dedup();
    let names: Vec<_> = owners.iter().map(|owner| t(owner.action().name)).collect();
    (!names.is_empty()).then(|| t_with("settings.keys.taken", names.join(", ")))
}

/// The actions whose name has `wanted` in it.
pub fn actions_about(area: Area, wanted: &str) -> impl Iterator<Item = &'static Action> {
    ACTIONS.iter().filter(move |action| {
        action.area == area && (wanted.is_empty() || t(action.name).to_lowercase().contains(wanted))
    })
}

impl SettingsView {
    pub(super) fn action_keys(&self, area: Area, cx: &mut Context<Self>) -> AnyElement {
        let map = map_of(&self.now);
        let rows = actions_about(area, &self.wanted).map(|action| self.keys_row(action, &map, cx));
        div().children(rows.collect::<Vec<_>>()).into_any_element()
    }

    fn keys_row(&self, action: &'static Action, map: &KeyMap, cx: &mut Context<Self>) -> AnyElement {
        if let Some(new) = self.new_keys.as_ref().filter(|new| new.action == action.id) {
            return self.new_keys_row(action, new, map, cx);
        }
        let spoken = map.of(action.id).map(shortcut).collect::<Vec<_>>().join(", ");
        let has_none = spoken.is_empty();
        let spoken = if has_none { t("settings.keys.none").to_string() } else { spoken };
        let raised = colors(cx).raised;
        let keys = pressable(action.name, format!("{}, {spoken}", t(action.name)), cx)
            .debug_selector(|| format!("keys-{}", action.id.name()))
            .min_h(px(34.))
            .min_w(px(60.))
            .px(px(6.))
            .gap(px(12.))
            .justify_end()
            .rounded(px(9.))
            .cursor_pointer()
            .hover(move |style| style.bg(raised))
            .when(has_none, |keys| keys.text_color(colors(cx).muted).child(t("settings.keys.none")))
            .children(map.of(action.id).map(|keys| caps(keys, cx)))
            .on_click(cx.listener(move |view, _, window, cx| view.hear_keys(action.id, window, cx)));
        row(t(action.name), keys).into_any_element()
    }

    /// Waits for the new keys, shows them, and says whose they are now.
    fn new_keys_row(&self, action: &'static Action, new: &NewKeys, map: &KeyMap, cx: &mut Context<Self>) -> AnyElement {
        let taken = new.pressed.as_ref().and_then(|keys| taken_from(map, keys, action.id));
        let words = match (&new.pressed, &taken) {
            (None, _) => t("settings.keys.press").to_string(),
            (Some(keys), None) => shortcut(keys),
            (Some(keys), Some(taken)) => format!("{}, {taken}", shortcut(keys)),
        };
        let is_taken = taken.is_some();
        let pressed = div()
            .id("new-keys")
            .debug_selector(|| "new-keys".into())
            .track_focus(&new.focus)
            .role(Role::Status)
            .aria_label(format!("{}, {words}", t(action.name)))
            .min_h(px(34.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(9.))
            .border_1()
            .border_color(colors(cx).accent_text)
            .map(|field| match &new.pressed {
                Some(keys) => field.child(caps(keys, cx)),
                None => field.text_color(colors(cx).muted).child(t("settings.keys.press")),
            });
        let taken = taken.map(|taken| {
            div()
                .debug_selector(|| "keys-taken".into())
                .text_size(letters(13., cx))
                .text_color(colors(cx).danger)
                .child(taken)
        });
        let mut choices = div().pb(px(6.)).flex().flex_wrap().items_center().justify_end().gap(px(8.)).children(taken);
        let mut choice = |label: &'static str, work: fn(&mut Self, ActionId, &mut Context<Self>)| {
            let id = action.id;
            // The keyboard stays with the field, which would hear Tab and Enter as new keys.
            let press = button(None, label, format!("{}, {}", t(label), t(action.name)), cx)
                .tab_stop(false)
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |view, _, _, cx| work(view, id, cx)));
            choices = std::mem::replace(&mut choices, div()).child(press);
        };
        if new.pressed.is_some() {
            choice(if is_taken { "settings.keys.take" } else { "settings.keys.save" }, |view, _, cx| {
                view.save_keys(cx);
            });
        }
        if map.of(action.id).next().is_some() {
            choice("settings.keys.remove", |view, id, cx| view.set_keys(id, None, cx));
        }
        if self.now.keys.contains_key(action.id.name()) {
            choice("settings.keys.usual", |view, id, cx| view.usual_keys(id, cx));
        }
        choice("settings.keys.cancel", |view, _, cx| view.stop_hearing(cx));
        div()
            .child(row(div().font_weight(FontWeight(640.)).child(t(action.name)), pressed))
            .child(choices)
            .into_any_element()
    }

    fn hear_keys(&mut self, action: ActionId, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let (view, of_field) = (cx.weak_entity(), focus.clone());
        let heard = cx.intercept_keystrokes(move |event, window, cx| {
            if of_field.is_focused(window) {
                cx.stop_propagation();
                // The page may be closed by now.
                let _ = view.update(cx, |view, cx| view.heard(event, cx));
            }
        });
        let left = cx.on_blur(&focus, window, |view, _, cx| view.stop_hearing(cx));
        self.new_keys =
            Some(NewKeys { action, pressed: None, pressed_at: Instant::now(), focus, _heard: heard, _left: left });
        cx.notify();
    }

    fn heard(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        let Some(new) = &mut self.new_keys else { return };
        let held = event.keystroke.modifiers;
        let is_plain = !held.control && !held.alt && !held.shift;
        // The Windows key belongs to Windows, and AltGr types a sign.
        if held.platform || held.function || event.input_preference == InputPreference::CharacterInput {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if is_plain => return self.stop_hearing(cx),
            "enter" if is_plain && new.pressed.is_some() => return self.save_keys(cx),
            _ => {}
        }
        let key = event.keystroke.key.to_lowercase();
        let press = Press { ctrl: held.control, alt: held.alt, shift: held.shift, key };
        new.pressed = Some(joined(new.pressed.take(), new.pressed_at.elapsed(), press));
        new.pressed_at = Instant::now();
        cx.notify();
    }

    fn save_keys(&mut self, cx: &mut Context<Self>) {
        if let Some(NewKeys { action, pressed: Some(keys), .. }) = self.new_keys.take() {
            self.set_keys(action, Some(keys), cx);
        }
    }

    fn set_keys(&mut self, action: ActionId, keys: Option<Keys>, cx: &mut Context<Self>) {
        self.stop_hearing(cx);
        self.change(move |settings| map_of(settings).give(&mut settings.keys, action, keys.clone()), cx);
    }

    fn usual_keys(&mut self, action: ActionId, cx: &mut Context<Self>) {
        self.stop_hearing(cx);
        self.change(move |settings| _ = settings.keys.remove(action.name()), cx);
    }

    pub(super) fn stop_hearing(&mut self, cx: &mut Context<Self>) {
        self.new_keys = None;
        cx.notify();
    }

    /// Nothing to go back to shows nothing.
    pub(super) fn reset_keys(&self, label: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.now.keys.is_empty() {
            return None;
        }
        let reset = button(None, "settings.keys.usual", t(label), cx)
            .on_click(cx.listener(|view, _, _, cx| view.change(|settings| settings.keys.clear(), cx)));
        Some(row(t(label), reset).into_any_element())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/shortcuts.rs"]
mod tests;
