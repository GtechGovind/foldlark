//! The head of the open sheet: its name, what is in it, and what is done most, one click away.

use std::{cell::Cell, rc::Rc};

use backend_core::{actions::ActionId, navigation::Place, settings::Tool};
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::{Disableable, ElementExt, button::Button, tooltip::Tooltip};

use super::{MainWindow, words};
use crate::{
    files::{Branch, FolderFacts},
    menus::{self, Menu},
    ui::{
        controls::{component_icon, icon_button, pressable, text_button, with_shortcut},
        icons::icon,
        text::{counted, number, size, t, t_with},
        theme::{Colors, colors, sizes},
        touch,
    },
};

const HEIGHT: f32 = 68.;
/// In a narrower sheet, the size of what is selected would take the room of the name.
const FOR_SIZE: f32 = 860.;

impl MainWindow {
    /// `None` on Home and in Settings, which have heads of their own.
    pub(super) fn head(&self, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panes = self.active_panes()?;
        let place = &panes.active().current().place;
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
        let facts = self.active_pane()?.facts(cx);
        let bar = bar.pl(px(20.)).pr(px(14.)).child(self.title(place, facts, width, cx));
        if facts.is_failed {
            return Some(bar.into_any_element());
        }
        let bar = if *place == Place::RecycleBin {
            bar.child(self.tool_button(Tool::Arrange, shown.view_as, cx))
                .child(self.tool_button(Tool::Gap, shown.view_as, cx))
                .child(self.labelled("undo", "window.tool.restore", ActionId::RestoreFromBin, true, cx))
                .child(div().w(px(8.)).flex_none())
                .child(self.labelled("trash", "window.tool.empty", ActionId::EmptyRecycleBin, false, cx))
        } else if *place == Place::Photos {
            bar.child(self.tool_button(Tool::Arrange, shown.view_as, cx))
                .child(self.tool_button(Tool::Gap, shown.view_as, cx))
                .child(self.labelled("download", "window.tool.import", ActionId::ImportPhotos, true, cx))
        } else {
            bar.children(self.tools(width, shown.view_as, cx))
        };
        Some(bar.into_any_element())
    }

    /// The name, which turns into the path when it is clicked, and the counts.
    fn title(&self, place: &Place, facts: FolderFacts, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let name = self.place_name(place, cx);
        let folder = if let Place::Folder(folder) = place { Some(folder) } else { None };
        let full = SharedString::from(status(facts));
        let status =
            if width < FOR_SIZE { status(FolderFacts { selected_size: 0, ..facts }).into() } else { full.clone() };
        let branch = self.active_pane().and_then(|pane| pane.shown_folder()?.read(cx).branch());
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                self.drags_folder(
                    folder,
                    pressable("name", with_shortcut(t("window.address.type"), ActionId::EditAddress, cx), cx)
                        .debug_selector(|| "name".into())
                        .min_w(px(touch::target(0.)))
                        .px(px(4.))
                        .rounded(px(8.))
                        .cursor_text()
                        .text_size(px(sizes(cx).text + 10.))
                        .font_weight(gpui::FontWeight(680.))
                        .child(div().truncate().child(name))
                        .on_click(cx.listener(|this, _, window, cx| this.edit_address(window, cx))),
                    cx,
                ),
            )
            .child(
                div()
                    .id("status")
                    .role(Role::Status)
                    // A screen reader hears only names, not the texts inside.
                    .aria_label(full.clone())
                    .flex_none()
                    // On the line of the bigger letters beside it.
                    .pt(px(5.))
                    .whitespace_nowrap()
                    .text_color(colors.muted)
                    .child(status)
                    .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx)),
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
            None => with_shortcut(t(label), action, cx),
        };
        // Two actions may have the same icon.
        icon_button(label, icon, t(label))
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

/// Makes this a button that opens a menu below it.
pub(super) fn opens(
    button: Button,
    cx: &mut Context<MainWindow>,
    menu: impl Fn(&MainWindow, &mut Context<MainWindow>) -> Menu + 'static,
) -> AnyElement {
    let area = Rc::new(Cell::new(Bounds::default()));
    let drawn = area.clone();
    let button = button.on_click(cx.listener(move |this, _, window, cx| {
        menus::open_below(menu(this, cx), area.get(), this.run.clone(), window, cx);
    }));
    div().flex_none().on_prepaint(move |bounds, _, _| drawn.set(bounds)).child(button).into_any_element()
}

/// Such as "14 items", "4 of 14 shown" or "3 of 14 selected, 13.5 MB".
fn status(facts: FolderFacts) -> String {
    let of = |key, part, all| t_with(key, number(part)).replacen("{all}", &number(all), 1);
    if facts.is_failed {
        String::new()
    } else if facts.is_loading {
        match (facts.shown, facts.waited) {
            (0, None) => t("window.loading").into(),
            (0, Some(seconds)) => t_with("window.waiting", seconds),
            (shown, _) => t_with("window.items.so_far", number(shown)),
        }
    } else if facts.selected > 0 {
        let selected = of("window.selected_of", facts.selected, facts.shown);
        // Folders may have no size, so nothing is better than "0 bytes".
        if facts.selected_size > 0 { format!("{selected}, {}", size(facts.selected_size)) } else { selected }
    } else if facts.filtered_out > 0 {
        of("window.shown_of", facts.shown, facts.shown + facts.filtered_out)
    } else if facts.bin_size > 0 {
        format!("{}, {}", count(facts.shown), size(facts.bin_size))
    } else {
        count(facts.shown)
    }
}

fn count(items: usize) -> String {
    match items {
        0 => t("window.items.none").into(),
        _ => counted(items, "window.items.one", "window.items.many"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/head.rs"]
mod tests;
