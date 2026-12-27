//! The head of the open sheet: its name, what is in it, and what is done most, one click away.

use backend_core::{actions::ActionId, items::SortBy, navigation::Place};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
};

use super::{MainWindow, words};
use crate::{
    app::{Command, Run},
    files::{FolderFacts, ShownAs},
    ui::{
        controls::{component_icon, icon_button, pressable, text_button, with_shortcut},
        text::{number, size, t, t_with},
        theme::{colors, sizes},
    },
};

const HEIGHT: f32 = 68.;
/// Below this width most tools move into the menu with the three dots.
const ROOM: f32 = 760.;

type Tool = (&'static str, &'static str, ActionId);

const EDIT: [Tool; 5] = [
    ("cut", "action.cut", ActionId::Cut),
    ("copy", "action.copy", ActionId::Copy),
    ("paste", "action.paste", ActionId::Paste),
    ("edit", "action.rename", ActionId::Rename),
    ("trash", "action.delete", ActionId::Delete),
];
const VIEW: [Tool; 4] = [
    ("list", "window.view_details", ActionId::ViewDetails),
    ("grid", "window.view_icons", ActionId::ViewIcons),
    ("split", "window.split", ActionId::SplitPanes),
    ("terminal", "action.open_terminal", ActionId::OpenTerminal),
];

impl MainWindow {
    /// `None` on Home and in Settings, which have heads of their own.
    pub(super) fn head(&self, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panes = self.active_panes()?;
        let (place, is_split) = (&panes.active().current().place, panes.is_split());
        let shown = self.active_pane()?.shown_folder().map(|folder| folder.read(cx).view());
        let bar = div()
            .id("head")
            .role(Role::Toolbar)
            .aria_label(t("window.toolbar"))
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .overflow_hidden();
        if self.address.is_typing() {
            return Some(bar.px(px(14.)).child(self.address_box(cx)).into_any_element());
        }
        let shown = shown?;
        let gap = |width: f32| div().w(px(width)).flex_none();
        let bar = bar.pl(px(20.)).pr(px(14.)).child(self.title(place, cx));
        let button = |(icon, label, action): Tool, cx: &mut Context<Self>| self.action_button(icon, label, action, cx);
        let bar = if *place == Place::RecycleBin {
            bar.child(self.arrange_button(shown))
                .child(gap(10.))
                .child(self.labelled("undo", "window.tool.restore", ActionId::RestoreFromBin, true, cx))
                .child(gap(8.))
                .child(self.labelled("trash", "window.tool.empty", ActionId::EmptyRecycleBin, false, cx))
        } else if width < ROOM {
            bar.child(button(EDIT[1], cx))
                .child(button(EDIT[4], cx))
                .child(self.more_button(shown))
                .child(gap(4.))
                .child(self.new_button())
        } else {
            let selected = colors(cx).selected;
            let is_on = |action| match action {
                ActionId::ViewDetails => !shown.icons,
                ActionId::ViewIcons => shown.icons,
                ActionId::SplitPanes => is_split,
                _ => false,
            };
            bar.children(EDIT.map(|tool| button(tool, cx)))
                .child(gap(10.))
                .child(self.arrange_button(shown))
                .children(VIEW.map(|tool| {
                    let on = is_on(tool.2);
                    button(tool, cx)
                        .when(on, |button| button.bg(selected))
                        .when(tool.2 != ActionId::OpenTerminal, |button| button.toggled(on))
                }))
                .child(gap(10.))
                .child(self.new_button())
        };
        Some(bar.into_any_element())
    }

    /// The name, which turns into the path when it is clicked, and the counts.
    fn title(&self, place: &Place, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let name = words::place_name(place, &self.sidebar.drives);
        let texts = folder_texts(self.active_pane().map(|pane| pane.facts(cx)).unwrap_or_default()).join(", ");
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                pressable("name", with_shortcut(t("window.address.type"), ActionId::EditAddress), cx)
                    .debug_selector(|| "name".into())
                    .min_w_0()
                    .px(px(4.))
                    .rounded(px(8.))
                    .cursor_text()
                    .text_size(px(sizes(cx).text + 10.))
                    .font_weight(gpui::FontWeight(680.))
                    .child(div().truncate().child(name))
                    .on_click(cx.listener(|this, _, window, cx| this.edit_address(window, cx))),
            )
            .child(
                div()
                    .id("status")
                    .role(Role::Status)
                    // A screen reader hears only names, not the texts inside.
                    .aria_label(texts.clone())
                    .flex_none()
                    // On the line of the bigger letters beside it.
                    .pt(px(5.))
                    .whitespace_nowrap()
                    .text_color(colors.muted)
                    .child(texts),
            )
    }

    /// A button for one action. When it cannot run now, it is grey and says why.
    pub(super) fn action_button(
        &self,
        icon: &'static str,
        label: &'static str,
        action: ActionId,
        cx: &mut Context<Self>,
    ) -> Button {
        let blocked = action.action().blocked_by(&self.situation(action == ActionId::Paste, cx));
        let tooltip = match blocked {
            Some(needs) => t(words::blocked(needs)).to_string(),
            None => with_shortcut(t(label), action),
        };
        icon_button(icon, icon, t(label))
            .tooltip(tooltip)
            .disabled(blocked.is_some())
            .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
    }

    fn labelled(
        &self,
        icon: &'static str,
        label: &'static str,
        action: ActionId,
        is_main: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let blocked = action.action().blocked_by(&self.situation(false, cx)).is_some();
        text_button(label, t(label), is_main, cx)
            .icon(component_icon(icon))
            .disabled(blocked)
            .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
    }

    fn new_button(&self) -> impl IntoElement + use<> {
        let run = self.run.clone();
        Button::new("new")
            .primary()
            .icon(component_icon("plus"))
            .label(t("window.tool.new"))
            .h(px(38.))
            .px(px(16.))
            .rounded(px(11.))
            .font_weight(gpui::FontWeight(620.))
            .dropdown_menu(move |menu, _, _| {
                [("folder-plus", ActionId::NewFolder), ("file-plus", ActionId::NewFile)]
                    .into_iter()
                    .fold(menu, |menu, (icon, action)| menu.item(entry(action, &run).icon(component_icon(icon))))
            })
    }

    /// How the folder is sorted and divided.
    fn arrange_button(&self, shown: ShownAs) -> impl IntoElement + use<> {
        let run = self.run.clone();
        icon_button("arrange", "sort", t("window.tool.arrange"))
            .dropdown_menu(move |menu: PopupMenu, _, _| arrange(menu, shown, &run))
    }

    /// Every tool that a narrow window has no room for.
    fn more_button(&self, shown: ShownAs) -> impl IntoElement + use<> {
        let run = self.run.clone();
        icon_button("more", "more", t("window.tool.more")).dropdown_menu(move |menu: PopupMenu, _, _| {
            let tool =
                |menu: PopupMenu, (icon, _, action): Tool| menu.item(entry(action, &run).icon(component_icon(icon)));
            let menu = [EDIT[0], EDIT[2], EDIT[3]].into_iter().fold(menu, tool).separator();
            arrange(VIEW.into_iter().fold(menu, tool).separator(), shown, &run)
        })
    }
}

fn arrange(menu: PopupMenu, shown: ShownAs, run: &Run) -> PopupMenu {
    let sorts = [
        (SortBy::Name, ActionId::SortByName),
        (SortBy::Date, ActionId::SortByDate),
        (SortBy::Type, ActionId::SortByType),
        (SortBy::Size, ActionId::SortBySize),
    ];
    sorts
        .into_iter()
        .fold(menu, |menu, (by, action)| menu.item(entry(action, run).checked(shown.order.by == by)))
        .separator()
        .item(entry(ActionId::GroupByDate, run).checked(shown.is_grouped))
}

fn entry(action: ActionId, run: &Run) -> PopupMenuItem {
    let run = run.clone();
    PopupMenuItem::new(t(action.action().name)).on_click(move |_, window, cx| run(Command::Action(action), window, cx))
}

/// Such as "14 items" and "2 hidden by the filter", or "3 of 14 selected, 13.5 MB".
fn folder_texts(facts: FolderFacts) -> Vec<String> {
    if facts.is_loading && facts.shown == 0 {
        return vec![t("window.loading").into()];
    }
    let shown = if facts.selected > 0 {
        let selected = t_with("window.selected_of", number(facts.selected));
        let selected = selected.replacen("{all}", &number(facts.shown), 1);
        // Folders have no size here, so nothing is better than "0 bytes".
        if facts.selected_size > 0 { format!("{selected}, {}", size(facts.selected_size)) } else { selected }
    } else {
        count(facts.shown)
    };
    let filtered = facts.is_filtered.then(|| t_with("window.filtered", number(facts.filtered_out)));
    [Some(shown), filtered].into_iter().flatten().collect()
}

fn count(items: usize) -> String {
    match items {
        0 => t("window.items.none").into(),
        1 => t("window.items.one").into(),
        _ => t_with("window.items.many", number(items)),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/head.rs"]
mod tests;
