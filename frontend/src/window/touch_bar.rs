//! What is done most with files, at the bottom of the sheet where the thumbs are. Only while fingers are used.

use backend_core::{actions::ActionId, navigation::Place};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::Disableable;

use super::MainWindow;
use crate::{
    app::Command,
    search::sign_of,
    ui::{controls::icon_button, text::t, theme::colors, touch},
};

pub(super) const HEIGHT: f32 = 60.;
/// The toolbar above the files leaves these out while they are here.
pub(super) const EDIT: [ActionId; 5] =
    [ActionId::Cut, ActionId::Copy, ActionId::Paste, ActionId::Rename, ActionId::Delete];
/// What the keyboard and the mouse do in other ways.
const MORE: [ActionId; 2] = [ActionId::MoveTo, ActionId::PutOnShelf];

impl MainWindow {
    /// `None` for the mouse, and where no files are.
    pub(super) fn touch_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !touch::is_on() || self.address.is_typing() {
            return None;
        }
        let pane = self.active_pane().filter(|pane| pane.shown_folder().is_some())?;
        let has_selection = pane.facts(cx).selected > 0;
        // The bin has its own two buttons in the head.
        let is_bin = self.current().is_some_and(|(_, place)| place == Place::RecycleBin);
        let edit: Vec<_> = EDIT
            .iter()
            .chain(&MORE)
            .filter(|_| !is_bin)
            .map(|action| {
                let icon = sign_of(*action);
                let button = self.action_button(icon, action.action().name, *action, cx);
                button.debug_selector(move || format!("touch-{icon}"))
            })
            .collect();
        let is_several = touch::selects_several();
        let selected = colors(cx).selected;
        let several = icon_button("touch-several", "check", t("window.select_several"))
            .debug_selector(|| "touch-several".into())
            .toggled(is_several)
            .when(is_several, |button| button.bg(selected))
            .on_click(cx.listener(|_, _, _, cx| {
                touch::select_several(!touch::selects_several());
                cx.notify();
            }));
        let more = icon_button("touch-more", "more", t("window.tool.more"))
            .debug_selector(|| "touch-more".into())
            .disabled(!has_selection)
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.run(Command::ShowMenu(event.position()), window, cx);
            }));
        let bar = div()
            .id("touch-bar")
            .debug_selector(|| "touch-bar".into())
            .role(Role::Toolbar)
            .aria_label(t("window.touch_bar"))
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_around()
            .px(px(10.))
            .border_t_1()
            .border_color(colors(cx).line);
        Some(bar.children(edit).child(several).child(more).into_any_element())
    }
}
