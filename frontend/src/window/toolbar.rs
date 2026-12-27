//! The buttons above the files: what is done most, one click away.

use backend_core::{actions::ActionId, items::SortBy, navigation::Place};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    Disableable, Selectable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
};

use super::MainWindow;
use crate::{
    app::{Command, Run},
    files::ShownAs,
    ui::{
        controls::{component_icon, icon_button},
        text::t,
        theme::colors,
    },
};

const HEIGHT: f32 = 50.;

impl MainWindow {
    /// `None` on Home, which has its own buttons.
    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panes = self.active_panes()?;
        let (place, is_split) = (&panes.active().current().place, panes.is_split());
        let shown = self.active_pane()?.shown_folder()?.read(cx).view();
        let bar = div()
            .id("toolbar")
            .role(Role::Toolbar)
            .aria_label(t("window.toolbar"))
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(10.))
            .overflow_hidden()
            .border_b_1()
            .border_color(colors(cx).line);
        let space = div().flex_1();
        let bar = if *place == Place::RecycleBin {
            bar.child(self.labelled("undo", "window.tool.restore", ActionId::RestoreFromBin, cx))
                .child(self.action_button("trash", "action.delete_forever", ActionId::DeleteForever, cx))
                .child(space)
                .child(self.arrange_button(shown))
                .child(self.labelled("trash", "window.tool.empty", ActionId::EmptyRecycleBin, cx))
        } else {
            let tools = [
                ("cut", "action.cut", ActionId::Cut),
                ("copy", "action.copy", ActionId::Copy),
                ("paste", "action.paste", ActionId::Paste),
                ("edit", "action.rename", ActionId::Rename),
                ("trash", "action.delete", ActionId::Delete),
            ];
            bar.child(self.new_button())
                .child(div().w(px(6.)))
                .children(tools.map(|(icon, label, action)| self.action_button(icon, label, action, cx)))
                .child(space)
                .when(is_split, |bar| {
                    bar.child(self.labelled("move", "window.tool.move_across", ActionId::MoveToOtherPane, cx))
                })
                .child(self.arrange_button(shown))
                .child(self.action_button("terminal", "action.open_terminal", ActionId::OpenTerminal, cx))
        };
        Some(bar.into_any_element())
    }

    fn labelled(&self, icon: &'static str, label: &'static str, action: ActionId, cx: &mut Context<Self>) -> Button {
        let blocked = action.action().blocked_by(&self.situation(false, cx)).is_some();
        Button::new(label)
            .outline()
            .icon(component_icon(icon))
            .label(t(label))
            .h(px(34.))
            .rounded(px(8.))
            .disabled(blocked)
            .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
    }

    fn new_button(&self) -> impl IntoElement + use<> {
        let run = self.run.clone();
        Button::new("new")
            .primary()
            .icon(component_icon("plus"))
            .label(t("window.tool.new"))
            .h(px(34.))
            .rounded(px(8.))
            .dropdown_menu(move |menu, _, _| {
                let items = [("folder", ActionId::NewFolder), ("file", ActionId::NewFile)];
                items
                    .into_iter()
                    .fold(menu, |menu, (icon, action)| menu.item(entry(action, &run).icon(component_icon(icon))))
            })
    }

    /// How the folder is sorted and divided.
    fn arrange_button(&self, shown: ShownAs) -> impl IntoElement + use<> {
        let run = self.run.clone();
        icon_button("arrange", "sort", t("window.tool.arrange")).selected(shown.is_grouped).dropdown_menu(
            move |menu: PopupMenu, _, _| {
                let sorts = [
                    (SortBy::Name, ActionId::SortByName),
                    (SortBy::Date, ActionId::SortByDate),
                    (SortBy::Type, ActionId::SortByType),
                    (SortBy::Size, ActionId::SortBySize),
                ];
                let menu = sorts
                    .into_iter()
                    .fold(menu, |menu, (by, action)| menu.item(entry(action, &run).checked(shown.order.by == by)));
                menu.separator().item(entry(ActionId::GroupByDate, &run).checked(shown.is_grouped))
            },
        )
    }
}

fn entry(action: ActionId, run: &Run) -> PopupMenuItem {
    let run = run.clone();
    PopupMenuItem::new(t(action.action().name)).on_click(move |_, window, cx| run(Command::Action(action), window, cx))
}
