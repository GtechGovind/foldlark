//! Every action with a shortcut, on one page. The ones that matter most come first.

use backend_core::{
    actions::{ACTIONS, ActionId, Area, Shortcut, shortcuts},
    settings::Backspace,
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{WindowExt, scroll::ScrollableElement};

use super::{
    SettingsView,
    controls::{button, caps, key_caps},
    draw::row,
};
use crate::{
    app::Backend,
    transfers::sheet,
    ui::{controls::icon_button, text::t, theme::colors},
};

const WIDTH: f32 = 820.;
const TOP: f32 = 110.;
const HEAD: f32 = 72.;

const FILES: [(&str, ActionId); 12] = [
    ("settings.help.open", ActionId::Open),
    ("settings.help.preview", ActionId::Preview),
    ("settings.help.rename", ActionId::Rename),
    ("settings.help.cut", ActionId::Cut),
    ("settings.help.copy", ActionId::Copy),
    ("settings.help.paste", ActionId::Paste),
    ("settings.help.copy_path", ActionId::CopyPath),
    ("settings.help.delete", ActionId::Delete),
    ("settings.help.undo", ActionId::Undo),
    ("settings.help.new_folder", ActionId::NewFolder),
    ("settings.help.select_all", ActionId::SelectAll),
    ("settings.help.properties", ActionId::ShowProperties),
];
const PLACES: [(&str, ActionId); 10] = [
    ("settings.help.search", ActionId::ShowCommands),
    ("settings.help.back", ActionId::GoBack),
    ("settings.help.up", ActionId::GoUp),
    ("settings.help.path", ActionId::EditAddress),
    ("settings.help.new_tab", ActionId::NewTab),
    ("settings.help.close_tab", ActionId::CloseTab),
    ("settings.help.next_tab", ActionId::NextTab),
    ("settings.help.terminal", ActionId::OpenTerminal),
    ("settings.help.filter", ActionId::FilterFolder),
    ("settings.help.hidden", ActionId::ShowHidden),
];
const REST: [(&str, ActionId); 2] =
    [("settings.help.refresh", ActionId::Refresh), ("settings.help.help", ActionId::ShowHelp)];
/// On the page "Keys and mouse".
const SHORT: [(&str, ActionId); 6] = [
    ("settings.help.search", ActionId::ShowCommands),
    ("settings.help.path", ActionId::EditAddress),
    ("settings.help.preview", ActionId::Preview),
    ("settings.help.rename", ActionId::Rename),
    ("settings.help.terminal", ActionId::OpenTerminal),
    ("settings.help.two_sides", ActionId::SplitPanes),
];

pub fn show_help(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog, window, cx| {
        let whole = window.viewport_size();
        // A low window needs the space around the page more than the page does.
        let top = px(TOP).min(whole.height * 0.08);
        let tallest = whole.height - top * 2. - px(HEAD);
        let columns = div()
            .flex()
            .gap(px(48.))
            .px(px(28.))
            .pb(px(26.))
            .child(column("settings.help.files", file_lines(cx), cx))
            .child(column("settings.help.window", window_lines(cx), cx));
        let inside = div().child(head()).child(div().max_h(tallest).child(columns).overflow_y_scrollbar());
        sheet(dialog, WIDTH, 0., t("settings.help.title"), inside, cx)
            .margin_top(if whole.height > px(TOP * 2. + 640.) { px(TOP) } else { top })
    });
}

fn head() -> Div {
    div()
        .h(px(HEAD))
        .flex()
        .items_center()
        .pl(px(28.))
        .pr(px(16.))
        .child(
            div()
                .id("help-title")
                .role(Role::Heading)
                .aria_label(t("settings.help.title"))
                .flex_1()
                .text_size(px(22.))
                .font_weight(FontWeight(680.))
                .child(t("settings.help.title")),
        )
        .child(
            icon_button("help-close", "close", t("settings.help.close"))
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
}

fn column(title: &'static str, lines: Vec<AnyElement>, cx: &App) -> Div {
    let title =
        div().pb(px(6.)).text_size(px(13.)).font_weight(FontWeight(640.)).text_color(colors(cx).muted).child(t(title));
    div().flex_1().min_w_0().child(title).children(lines)
}

fn file_lines(cx: &App) -> Vec<AnyElement> {
    FILES.into_iter().chain(others(Area::Files)).map(|(name, id)| line(name, id, cx)).collect()
}

/// Every line that stands for an action.
#[cfg(test)]
pub(super) fn all() -> Vec<(&'static str, ActionId)> {
    let named = FILES.into_iter().chain(PLACES).chain(REST);
    named.chain(others(Area::Files)).chain(others(Area::Window)).collect()
}

/// The actions with a shortcut that have no short name above, in the order of the one list.
fn others(area: Area) -> impl Iterator<Item = (&'static str, ActionId)> {
    let is_named = |id| FILES.iter().chain(&PLACES).chain(&REST).any(|(_, named)| *named == id);
    let has_shortcut = |id| shortcuts(id).next().is_some();
    let others = ACTIONS.iter().filter(move |it| it.area == area && has_shortcut(it.id) && !is_named(it.id));
    others.map(|action| (action.name, action.id))
}

fn window_lines(cx: &App) -> Vec<AnyElement> {
    let (scroll, swipe) = Backend::engine(cx).settings.read(|settings| (settings.stack_scroll, settings.swipe));
    let mut lines: Vec<_> = PLACES.iter().map(|(name, id)| line(name, *id, cx)).collect();
    // Only what is switched on.
    if scroll {
        let keys = ["window.key.alt", "settings.help.key.scroll"].map(|key| t(key).to_string());
        lines.push(with_caps("settings.help.stack", key_caps(keys, cx)));
    }
    if swipe {
        lines.push(with_caps("settings.help.swipe", key_caps([t("settings.help.key.swipe").to_string()], cx)));
    }
    lines.extend(REST.into_iter().chain(others(Area::Window)).map(|(name, id)| line(name, id, cx)));
    lines
}

fn line(name: &'static str, id: ActionId, cx: &App) -> AnyElement {
    with_caps(name, div().children(keys_of(id, cx).map(|keys| caps(&keys, cx))))
}

/// The shortcut people know best. Backspace does what the user chose.
fn keys_of(id: ActionId, cx: &App) -> Option<Shortcut<'static>> {
    let mut all = shortcuts(id);
    let backspace = Shortcut { ctrl: false, alt: false, shift: false, key: "backspace" };
    let goes_up = Backend::engine(cx).settings.read(|settings| settings.backspace) == Backspace::Up;
    match id {
        ActionId::GoBack if !goes_up => Some(backspace),
        ActionId::GoUp if goes_up => Some(backspace),
        ActionId::EditAddress => all.find(|keys| keys.ctrl),
        _ => all.next(),
    }
}

fn with_caps(name: &'static str, caps: Div) -> AnyElement {
    div()
        .debug_selector(|| name.into())
        .h(px(36.))
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(px(14.))
        .font_weight(FontWeight(500.))
        .child(div().flex_1().min_w_0().truncate().child(t(name)))
        .child(caps)
        .into_any_element()
}

impl SettingsView {
    pub(super) fn shortcut_list(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let rows = SHORT.map(|(name, id)| row(t(name), div().children(keys_of(id, cx).map(|keys| caps(&keys, cx)))));
        let all = button(None, "settings.show_all", t(label), cx).on_click(|_, window, cx| show_help(window, cx));
        div().children(rows).child(row(t(label), all)).into_any_element()
    }
}
