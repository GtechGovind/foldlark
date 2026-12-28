//! How tags look: a small shape in one of the colours the app has. The shape helps where colours look alike.

use std::path::Path;

use backend_core::{
    items::ItemPath,
    organise::{COLORS, List, ListKind, Listed, Marks, Organised, SHAPES, TagLook},
};
use gpui::{AnyElement, App, Div, FontWeight, Rgba, SharedString, div, prelude::*, px, relative};

use super::now;
use crate::{
    app::{Command, Organising, Run},
    ui::{
        controls::{pressable, quiet},
        icons::{Icon, icon},
        text::{t, t_with},
        theme::colors,
    },
};

/// More shapes would push the name away.
const MOST_SIGNS: usize = 4;
const SIGN: f32 = 13.;
const SIGN_GAP: f32 = 4.;

const SHAPE_ICONS: [&str; SHAPES as usize] = ["tag-circle", "tag-square", "tag-triangle", "tag-diamond", "tag-star"];
pub const SHAPE_NAMES: [&str; SHAPES as usize] =
    ["tools.shape.circle", "tools.shape.square", "tools.shape.triangle", "tools.shape.diamond", "tools.shape.star"];
pub const COLOR_NAMES: [&str; COLORS as usize] = [
    "tools.color.1",
    "tools.color.2",
    "tools.color.3",
    "tools.color.4",
    "tools.color.5",
    "tools.color.6",
    "tools.color.7",
];

pub fn color_of(look: TagLook, cx: &App) -> Rgba {
    let it = colors(cx);
    let all: [Rgba; COLORS as usize] = [it.document, it.pdf, it.sheet, it.image, it.video, it.archive, it.muted];
    all[usize::from(look.color % COLORS)]
}

pub fn icon_of(list: &List) -> &'static str {
    match list.kind {
        ListKind::Tag => SHAPE_ICONS[usize::from(list.look.shape % SHAPES)],
        ListKind::Collection => "shelf",
        ListKind::Search => "search",
    }
}

/// The shape of a tag, or the icon of another list.
pub fn sign(list: &List, size: f32, cx: &App) -> Icon {
    let is_tag = list.kind == ListKind::Tag;
    icon(icon_of(list), px(size)).text_color(if is_tag { color_of(list.look, cx) } else { colors(cx).text })
}

/// The shapes beside the name of an item, a sign for a note, and how wide all of it is.
/// Collections say nothing about the item itself.
pub fn signs(now: &Organised, marks: &Marks, cx: &App) -> Option<(Div, f32)> {
    let tags = tags_of(now, marks).take(MOST_SIGNS).map(|tag| sign(tag, SIGN, cx));
    let tags: Vec<Icon> =
        tags.chain(has_note(marks).then(|| icon("note", px(SIGN)).text_color(colors(cx).muted))).collect();
    let width = tags.len() as f32 * (SIGN + SIGN_GAP) - SIGN_GAP;
    (!tags.is_empty()).then(|| (div().flex_none().flex().items_center().gap(px(SIGN_GAP)).children(tags), width))
}

/// Such as "plan.pdf, Work, Urgent, has a note".
pub fn spoken(name: &str, now: &Organised, marks: &Marks) -> String {
    let tags = tags_of(now, marks).map(|tag| tag.name.as_str());
    let note = has_note(marks).then(|| t("tools.has_note"));
    [name].into_iter().chain(tags).chain(note).collect::<Vec<_>>().join(", ")
}

fn tags_of<'a>(now: &'a Organised, marks: &'a Marks) -> impl Iterator<Item = &'a List> {
    marks.lists.iter().filter_map(|id| now.list(*id)).filter(|list| list.kind == ListKind::Tag)
}

fn has_note(marks: &Marks) -> bool {
    !marks.note.is_empty()
}

/// Tags, collections and the note of one item, for the details panel. `None` when it has none.
pub fn about(item: &Path, run: Run, cx: &App) -> Option<AnyElement> {
    let (all, colors) = (now(cx), colors(cx));
    let marks = all.of(item)?;
    let lists = marks.lists.iter().filter_map(|id| all.list(*id)).map(|list| {
        let (run, place) = (run.clone(), backend_core::navigation::Place::List(Listed::Saved(list.id)));
        pressable(("about-list", list.id.0 as usize), t_with("tools.open_list", &list.name), cx)
            .h(px(28.))
            .max_w_full()
            .gap(px(6.))
            .px(px(9.))
            .rounded(px(9.))
            .cursor_pointer()
            .bg(quiet(cx))
            .child(sign(list, 13., cx))
            .child(div().min_w_0().truncate().child(list.name.clone()))
            .on_click(move |_, window, cx| run(Command::Go(place.clone()), window, cx))
    });
    let lists: Vec<_> = lists.collect();
    let note = has_note(marks).then(|| {
        let (text, item) = (SharedString::from(marks.note.clone()), ItemPath::from(item));
        pressable("about-note", t_with("tools.note.spoken", &text), cx)
            .rounded(px(9.))
            .cursor_pointer()
            .hover(|note| note.bg(colors.raised))
            .on_click(move |_, window, cx| run(Command::Organise(Organising::Note(item.clone())), window, cx))
            .child(div().min_w_0().line_height(relative(1.45)).font_weight(FontWeight(480.)).child(text))
    });
    let lists = (!lists.is_empty()).then(|| div().flex().flex_wrap().gap(px(6.)).children(lists));
    Some(div().flex_none().flex().flex_col().gap(px(12.)).children(lists).children(note).into_any_element())
}
