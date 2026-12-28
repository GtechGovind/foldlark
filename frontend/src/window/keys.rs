//! Keys that run actions, also those of two presses after each other.

use std::time::Duration;

use backend_core::{
    actions::{ActionId, Focus, Found, Press},
    navigation::Place,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    StatefulInteractiveElement, Styled, Task, Window, div, px,
};

use super::MainWindow;
use crate::{
    app,
    ui::{
        keys::keys,
        text,
        theme::{colors, small_shadow},
    },
};

/// Nobody remembers a first press any longer.
const PATIENCE: Duration = Duration::from_secs(3);

/// The first of two presses.
pub struct Begun {
    press: Press,
    _forget: Task<()>,
}

impl MainWindow {
    /// The file list moves with Page Up and jumps to letters, so shortcuts with these come before it.
    pub(super) fn on_key_first(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus_now(window, cx);
        if let Some(begun) = self.begun.take() {
            cx.notify();
            if self.press(event, Some(&begun.press), focus, window, cx) || event.keystroke.key == "escape" {
                return cx.stop_propagation();
            }
        }
        if self.escapes_fan(&event.keystroke.key, focus, cx) {
            return cx.stop_propagation();
        }
        if focus == Focus::Files && !self.press(event, None, Focus::Other, window, cx) {
            let held = event.keystroke.modifiers;
            let is_letter = !held.control && !held.alt && event.keystroke.key.chars().count() == 1;
            // The list would move its mark with these.
            let is_move =
                matches!(event.keystroke.key.as_str(), "up" | "down" | "home" | "end" | "pageup" | "pagedown");
            // Enter and the like may be for something inside the list, such as a column name.
            if is_letter || is_move && (held.control || held.shift) {
                self.press(event, None, focus, window, cx);
            }
        }
    }

    pub(super) fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus_now(window, cx);
        self.press(event, None, focus, window, cx);
    }

    /// True when the key was for us.
    fn press(
        &mut self,
        event: &KeyDownEvent,
        before: Option<&Press>,
        focus: Focus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A question must be answered first.
        if gpui_component::WindowExt::has_active_dialog(window, cx) {
            return false;
        }
        match app::action_for_key(event, before, focus, &keys(cx)) {
            // What was typed on the page of a tool would be lost, and nobody expects that from this key.
            Found::Action(ActionId::GoBack | ActionId::GoUp)
                if event.keystroke.key == "backspace" && self.is_at_tool() =>
            {
                return false;
            }
            // A key that is held down deletes once.
            Found::Action(ActionId::Delete | ActionId::DeleteForever) if event.is_held => {}
            Found::Action(action) => self.run_action(action, window, cx),
            Found::Waits => self.begun = app::press_of(event).map(|press| Begun { press, _forget: forget(cx) }),
            Found::Nothing => return false,
        }
        cx.notify();
        cx.stop_propagation();
        true
    }

    fn is_at_tool(&self) -> bool {
        self.current().is_some_and(|(_, place)| matches!(place, Place::Tool(_)))
    }

    /// Says that a second press is expected.
    pub(super) fn begun_keys(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let words = format!("{}, \u{2026}", text::press(&self.begun.as_ref()?.press));
        let note = div()
            .id("begun-keys")
            .debug_selector(|| "begun-keys".into())
            .role(Role::Status)
            .aria_label(words.clone())
            .px(px(16.))
            .py(px(9.))
            .rounded(px(11.))
            .bg(colors(cx).panel)
            .shadow(small_shadow(cx))
            .child(words);
        Some(div().absolute().bottom(px(28.)).left_0().right_0().flex().justify_center().child(note).into_any_element())
    }
}

fn forget(cx: &mut Context<MainWindow>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(PATIENCE).await;
        // The window may be closed by now.
        let _ = this.update(cx, |this, cx| {
            this.begun = None;
            cx.notify();
        });
    })
}
