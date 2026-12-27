//! Small building blocks that several parts of the screen share.

use backend_core::actions::ActionId;
use gpui::{App, Div, ElementId, InteractiveElement, Role, SharedString, Stateful, Styled, div, prelude::*, px};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
};

use super::{text, theme::colors};

/// A square button with one of our icons. The label is read aloud and shown at the pointer.
pub fn icon_button(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        // The icon takes three quarters of this.
        .with_size(px(24.))
        .icon(component_icon(icon))
        .size(px(34.))
        .rounded(px(7.))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// One of our icons for a button or menu of the component library.
pub fn component_icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

/// An empty box that works like a button, for content a normal button has no room for.
/// Give it `on_click`. Enter and Space then press it too.
pub fn pressable(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let focused = colors(cx).accent_text;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .items_center()
        // Always there, so that nothing moves when it gets its colour.
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focused))
}

/// A text with the shortcut of its action behind it, such as "Back (Alt Left)".
pub fn with_shortcut(label: &str, action: ActionId) -> String {
    match &action.action().shortcut {
        Some(shortcut) => format!("{label} ({})", text::shortcut(shortcut)),
        None => label.into(),
    }
}
