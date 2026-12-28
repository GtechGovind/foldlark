//! Where the view of a folder comes from, and using it for other folders.

use backend_core::{
    actions::ActionId,
    settings::{Applies, ViewSource},
};
use gpui::SharedString;

use super::{
    Shown,
    parts::act,
    rows::{Menu, Row},
};
use crate::{files::words::group_name, ui::text::t_with};

/// Its name says where the view comes from.
pub fn rule_row(shown: &Shown) -> Row {
    let (label, name) = match &shown.source {
        ViewSource::Usual => ("menus.rule.usual", None),
        ViewSource::Own => ("menus.rule.own", None),
        ViewSource::Rule(Applies::Path(path)) => ("menus.rule.path", Some(path.clone())),
        ViewSource::Rule(Applies::Content(kind)) => ("menus.rule.content", Some(kind_name(*kind))),
    };
    let name = name.map(|name| SharedString::from(t_with(label, name)));
    Row { name, ..Row::sub("folder", label, menu(shown)) }
}

fn menu(shown: &Shown) -> Menu {
    let content = shown.content.map(|kind| Row {
        name: Some(t_with("menus.rule.for_content", kind_name(kind)).into()),
        ..act(ActionId::ViewSameContent, "image", "menus.rule.for_content")
    });
    let mut uses = vec![act(ActionId::ViewBelow, "folder", "menus.rule.for_below")];
    uses.extend(content);
    uses.push(act(ActionId::ViewEverywhere, "grid", "menus.rule.for_all"));
    let reset = match &shown.source {
        ViewSource::Rule(_) => "menus.rule.remove",
        _ => "menus.rule.forget",
    };
    let is_usual = shown.source == ViewSource::Usual;
    let reset = Row { blocked: is_usual.then_some(""), ..act(ActionId::ResetView, "undo", reset) };
    Menu::new(vec![uses, vec![reset]])
}

fn kind_name(kind: backend_core::items::Kind) -> String {
    group_name(&backend_core::items::Common::Kind(kind)).to_string()
}
