//! The head of the open sheet: its name, what is in it, and what is done most, one click away.

use backend_core::{actions::ActionId, navigation::Place, settings::ViewAs};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, button::Button, tooltip::Tooltip};

use super::{MainWindow, words};
use crate::{
    files::{Branch, FolderFacts},
    menus::{self, Menu, Row},
    ui::{
        controls::{component_icon, icon_button, pressable, text_button, with_shortcut},
        icons::icon,
        text::{number, size, t, t_with},
        theme::{Colors, colors, sizes},
        touch,
    },
};

const HEIGHT: f32 = 68.;
/// Below this width most tools move into the menu with the three dots.
const ROOM: f32 = 800.;

pub(super) type Tool = (&'static str, &'static str, ActionId);

pub(super) const EDIT: [Tool; 5] = [
    ("cut", "action.cut", ActionId::Cut),
    ("copy", "action.copy", ActionId::Copy),
    ("paste", "action.paste", ActionId::Paste),
    ("edit", "action.rename", ActionId::Rename),
    ("trash", "action.delete", ActionId::Delete),
];
const VIEW: [Tool; 5] = [
    ("list", "window.view_details", ActionId::ViewDetails),
    ("grid", "window.view_icons", ActionId::ViewIcons),
    ("split", "window.split", ActionId::SplitPanes),
    ("split-down", "window.split_down", ActionId::SplitDown),
    ("terminal", "action.open_terminal", ActionId::OpenTerminal),
];

impl MainWindow {
    /// `None` on Home and in Settings, which have heads of their own.
    pub(super) fn head(&self, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panes = self.active_panes()?;
        let place = &panes.active().current().place;
        let (is_split, is_split_down) = (panes.has_two_columns(), panes.is_split_down());
        let shown = self.active_pane()?.shown_folder().map(|folder| folder.read(cx).view(cx));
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
            bar.child(self.arrange_button(cx))
                .child(gap(10.))
                .child(self.labelled("undo", "window.tool.restore", ActionId::RestoreFromBin, true, cx))
                .child(gap(8.))
                .child(self.labelled("trash", "window.tool.empty", ActionId::EmptyRecycleBin, false, cx))
        } else if width < ROOM {
            // For fingers these are in the bar at the bottom.
            let edit = if touch::is_on() { &[][..] } else { &[EDIT[1], EDIT[4]][..] };
            bar.children(edit.iter().map(|tool| button(*tool, cx)))
                .child(self.more_button(cx))
                .child(gap(4.))
                .child(self.new_button(cx))
        } else {
            let selected = colors(cx).selected;
            let is_on = |action| match action {
                ActionId::ViewDetails => shown.view_as == ViewAs::Rows,
                ActionId::ViewIcons => shown.view_as == ViewAs::Icons,
                ActionId::SplitPanes => is_split,
                ActionId::SplitDown => is_split_down,
                _ => false,
            };
            let edit = if touch::is_on() { &[][..] } else { &EDIT[..] };
            bar.children(edit.iter().map(|tool| button(*tool, cx)))
                .child(gap(10.))
                .child(self.arrange_button(cx))
                .children(VIEW.map(|tool| {
                    let on = is_on(tool.2);
                    button(tool, cx)
                        .when(on, |button| button.bg(selected))
                        .when(tool.2 != ActionId::OpenTerminal, |button| button.toggled(on))
                }))
                .child(gap(10.))
                .child(self.new_button(cx))
        };
        Some(bar.into_any_element())
    }

    /// The name, which turns into the path when it is clicked, and the counts.
    fn title(&self, place: &Place, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let name = words::place_name(place, &self.sidebar.drives);
        let folder = if let Place::Folder(folder) = place { Some(folder) } else { None };
        let texts = folder_texts(self.active_pane().map(|pane| pane.facts(cx)).unwrap_or_default()).join(", ");
        let branch = self.active_pane().and_then(|pane| pane.shown_folder()?.read(cx).branch());
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(folder.map(|folder| self.folder_sign(folder, cx)))
            .child(
                pressable("name", with_shortcut(t("window.address.type"), ActionId::EditAddress), cx)
                    .debug_selector(|| "name".into())
                    .min_w(px(touch::target(0.)))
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
            .children(branch.map(|branch| branch_sign(branch, &colors)))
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

    fn new_button(&self, cx: &mut Context<Self>) -> Button {
        let button = text_button("new", t("window.tool.new"), true, cx).icon(component_icon("plus"));
        opens(button, cx, |_, _| menus::new_menu())
    }

    /// How the folder is sorted and divided.
    fn arrange_button(&self, cx: &mut Context<Self>) -> Button {
        let button = icon_button("arrange", "sort", t("window.tool.arrange"));
        opens(button, cx, |this, cx| menus::arrange_menu(&this.shown(cx)))
    }

    /// Every tool that a narrow window has no room for.
    fn more_button(&self, cx: &mut Context<Self>) -> Button {
        opens(icon_button("more", "more", t("window.tool.more")), cx, |this, cx| {
            let now = this.situation(true, cx);
            let row = |(icon, label, action): Tool| Row::action(action, icon, label, &now);
            let edit = [EDIT[0], EDIT[2], EDIT[3]].map(row).into();
            let view = [VIEW[2], VIEW[3], VIEW[4]].map(row).into();
            let sort = Row::sub("sort", "window.tool.arrange", menus::arrange_menu(&this.shown(cx)));
            Menu::new(vec![edit, view, vec![sort]])
        })
    }
}

/// The branch of the repository around the folder, and how many files it lacks.
fn branch_sign(branch: Branch, colors: &Colors) -> impl IntoElement + use<> {
    let Branch { name, words, gone } = branch;
    let label = [Some(words.clone()), gone.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    div()
        .id("branch")
        .debug_selector(|| "branch".into())
        .role(Role::Status)
        .aria_label(label)
        .min_w_0()
        .max_w(px(260.))
        .pt(px(5.))
        .pl(px(6.))
        .flex()
        .items_center()
        .gap(px(5.))
        .text_color(colors.muted)
        .child(icon("git", px(14.)).text_color(colors.muted))
        .child(div().min_w_0().truncate().child(name))
        .children(gone.map(|gone| div().flex_none().whitespace_nowrap().child(format!("({gone})"))))
        .tooltip(move |window, cx| Tooltip::new(words.clone()).build(window, cx))
}

/// Makes this a button that opens a menu.
fn opens(
    button: Button,
    cx: &mut Context<MainWindow>,
    menu: impl Fn(&MainWindow, &mut Context<MainWindow>) -> Menu + 'static,
) -> Button {
    button.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
        menus::open(menu(this, cx), event.position(), this.run.clone(), window, cx);
    }))
}

/// Such as "14 items" and "2 hidden by the filter", or "3 of 14 selected, 13.5 MB".
fn folder_texts(facts: FolderFacts) -> Vec<String> {
    if facts.is_loading {
        return vec![match (facts.shown, facts.waited) {
            (0, None) => t("window.loading").into(),
            (0, Some(seconds)) => t_with("window.waiting", seconds),
            (shown, _) => t_with("window.items.so_far", number(shown)),
        }];
    }
    let shown = if facts.selected > 0 {
        let selected = t_with("window.selected_of", number(facts.selected));
        let selected = selected.replacen("{all}", &number(facts.shown), 1);
        // Folders have no size here, so nothing is better than "0 bytes".
        if facts.selected_size > 0 { format!("{selected}, {}", size(facts.selected_size)) } else { selected }
    } else if facts.bin_size > 0 {
        format!("{}, {}", count(facts.shown), size(facts.bin_size))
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
