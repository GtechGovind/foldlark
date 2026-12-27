//! Turns rows into the menu of the component library, which brings the keys, the focus and the
//! names for screen readers.

use std::rc::Rc;

use backend_core::items::ItemPath;
use backend_engine::shell::{App as OtherApp, Verb};
use gpui::{
    App, Entity, InteractiveElement, ParentElement, Pixels, SharedString, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Icon,
    menu::{PopupMenu, PopupMenuItem},
};

use super::{
    layer::{carry_out, choose_app, open_with},
    rows::{Choice, Row, verb_row},
};
use crate::{
    app::Run,
    ui::{
        text::{shortcut as shortcut_words, t},
        theme::{self, colors},
    },
};

/// Every row, so that a finger or a shaky hand can hit it.
const ROW: Pixels = px(36.);
const WIDTH: Pixels = px(300.);
/// More would only be hard to choose from. Windows' own chooser has the rest.
const MOST_APPS: usize = 6;

/// Adds the rows, with a line between the groups. `apps` opens beside "Open with".
pub fn add_rows(
    mut menu: PopupMenu,
    groups: Vec<Vec<Row>>,
    apps: Option<&Entity<PopupMenu>>,
    run: &Run,
    cx: &App,
) -> PopupMenu {
    menu = menu.min_w(WIDTH).accessibility_label(t("menus.title"));
    for (number, group) in groups.into_iter().enumerate() {
        if number > 0 {
            menu = menu.separator();
        }
        for row in group {
            menu = match (&row.choice, apps) {
                (Choice::OpenWith(_), Some(apps)) => {
                    let icon = icon(row.icon.unwrap_or_default());
                    menu.item(PopupMenuItem::submenu(t(row.label), apps.clone()).icon(icon))
                }
                _ => menu.item(item(row, run, cx)),
            };
        }
    }
    menu
}

/// What "Open with" shows.
pub enum Apps {
    Looking,
    /// The apps for a file, and verbs that came too late for the main menu.
    Found(Vec<OtherApp>, Vec<Verb>),
    /// The item turned out to be a folder.
    NotForFolders,
}

pub fn add_apps(mut menu: PopupMenu, apps: Apps, file: &ItemPath, run: &Run, cx: &App) -> PopupMenu {
    menu = menu.min_w(WIDTH);
    let (apps, late) = match apps {
        Apps::Looking => return menu.item(note("menus.looking_for_apps")),
        Apps::NotForFolders => return menu.item(note("menus.folder_opens_here")),
        Apps::Found(apps, late) => (apps, late),
    };
    let has_more = !apps.is_empty() || !late.is_empty();
    for app in apps.into_iter().take(MOST_APPS) {
        let (file, run, name) = (file.clone(), run.clone(), SharedString::from(app.name.clone()));
        menu = menu.item(
            PopupMenuItem::element({
                let name = name.clone();
                move |_, _| line(name.clone())
            })
            .accessibility_label(name)
            .on_click(move |_, window, cx| open_with(file.clone(), app.clone(), run.clone(), window, cx)),
        );
    }
    for verb in late {
        menu = menu.item(item(Row { icon: None, ..verb_row(file, verb) }, run, cx));
    }
    if has_more {
        menu = menu.separator();
    }
    let (file, run) = (file.clone(), run.clone());
    menu.item(
        PopupMenuItem::element(|_, _| line(t("menus.choose_app").into()).debug_selector(|| "menus.choose_app".into()))
            .accessibility_label(t("menus.choose_app"))
            .on_click(move |_, window, cx| choose_app(file.clone(), run.clone(), window, cx)),
    )
}

fn note(text: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| line(t(text).into()).debug_selector(|| text.into()))
        .accessibility_label(t(text))
        .disabled(true)
}

fn item(row: Row, run: &Run, cx: &App) -> PopupMenuItem {
    let colors = colors(cx);
    let color = match (row.blocked, row.danger) {
        (Some(_), _) => colors.muted,
        (None, true) => colors.danger,
        (None, false) => colors.text,
    };
    let hint: SharedString = match (row.blocked, row.shortcut) {
        (Some(reason), _) => t(reason).into(),
        (None, Some(shortcut)) => shortcut_words(&shortcut).into(),
        (None, None) => SharedString::default(),
    };
    let spoken = if hint.is_empty() { t(row.label).into() } else { format!("{}, {hint}", t(row.label)) };
    let blocked = row.blocked.is_some();
    let label = row.label;
    let (choice, run) = (row.choice, Rc::clone(run));
    let item = PopupMenuItem::element(move |_, _| {
        line(t(label).into()).debug_selector(|| label.into()).text_color(color).child(
            div()
                .flex_none()
                .text_size(px(12.5))
                .text_color(colors.muted)
                .when(!blocked, |hint| hint.font_family(theme::MONO))
                .child(hint.clone()),
        )
    })
    .accessibility_label(spoken)
    .disabled(blocked)
    .on_click(move |_, window, cx| carry_out(choice.clone(), run.clone(), window, cx));
    match row.icon {
        Some(name) => item.icon(icon(name).text_color(color)),
        None => item,
    }
}

/// The text of a row. A long app name is cut short instead of making the menu wider.
fn line(text: SharedString) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .h(ROW)
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().flex_1().min_w_0().truncate().child(text))
}

/// As tall as the row, because the component library makes its own rows as tall as their icon.
fn icon(name: &'static str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg")).w(px(17.)).h(ROW).mr(px(8.))
}
