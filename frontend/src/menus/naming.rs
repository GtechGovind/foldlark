//! The box where the user types another name for an entry of a menu.

use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use super::{
    draw::name,
    editor::{Editing, RENAME, row_that},
    layer::MenuLayer,
    levels::Levels,
    rows::Row,
};
use crate::{
    app::change_settings,
    ui::{
        text::t,
        theme::{colors, letters, shadow, sizes},
    },
};

/// The box for a new name.
pub struct Naming {
    input: Entity<InputState>,
    editing: Editing,
    id: SharedString,
    _events: [Subscription; 2],
}

/// The command that opens the box.
pub fn row(editing: &Editing, row: &Row) -> Row {
    let id = SharedString::from(row.id().to_owned());
    let name = name(row);
    row_that("edit", "menus.edit.rename", editing.clone(), move |layer, editing, window, cx| {
        layer.start_naming(editing, id.clone(), name.clone(), window, cx);
    })
}

impl MenuLayer {
    fn start_naming(
        &mut self,
        editing: Editing,
        id: SharedString,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |layer, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => layer.finish_naming(true, window, cx),
            // Another app has the keyboard for a while.
            InputEvent::Blur if input.read(cx).focus_handle(cx).is_focused(window) => {}
            InputEvent::Blur => {
                layer.naming = None;
                cx.notify();
            }
            InputEvent::Change | InputEvent::Focus => {}
        });
        let (this, focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // The text box would keep Escape for itself.
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && focus.is_focused(window) {
                cx.stop_propagation();
                // The window may be closing.
                let _ = this.update(cx, |layer, cx| layer.finish_naming(false, window, cx));
            }
        });
        self.naming = Some(Naming { input, editing, id, _events: [events, escape] });
        cx.notify();
    }

    /// Goes back to the editor, with the new name or without.
    fn finish_naming(&mut self, is_kept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.take() else { return };
        if is_kept {
            let name = naming.input.read(cx).value();
            let mut edit = self.changes(cx);
            // The name it has anyway is no change.
            let is_own = own_name(&self.plain.levels, &naming.id).is_some_and(|own| own == name);
            edit.rename(&naming.id, if is_own { "" } else { &name });
            change_settings(|settings| settings.set_menu(edit), cx);
        }
        self.edit(naming.editing, Some((&naming.id, RENAME)), window, cx);
    }

    /// The box for the new name, where the menu was.
    pub(super) fn naming_box(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_ref()?;
        let colors = colors(cx);
        let hint = div().text_size(letters(12.5, cx)).text_color(colors.muted).child(t("menus.edit.rename.hint"));
        let sheet = div()
            .id("menu-naming")
            .role(Role::Dialog)
            .aria_label(t("menus.edit.rename"))
            .w(px(300.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .occlude()
            .child(Input::new(&naming.input).aria_label(t("menus.edit.rename")))
            .child(hint);
        let place = anchored().position(naming.editing.corner).snap_to_window().child(sheet);
        Some(deferred(place).with_priority(1).into_any_element())
    }
}

/// What an entry is called without the user's change.
fn own_name(plain: &Levels, id: &str) -> Option<SharedString> {
    let row = plain.all().find(|row| row.id() == id)?;
    Some(name(row))
}
