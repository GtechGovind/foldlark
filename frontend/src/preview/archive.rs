//! What is in an archive, as one list with its folders.

use backend_core::items::{ItemKind, SortOrder, sort_items};
use backend_engine::archives::{Amount, Contents, contents::inside};
use gpui::{
    App, Context, FontWeight, IntoElement, Pixels, Render, Role, SharedString, UniformListScrollHandle, Window, div,
    point, prelude::*, px, uniform_list,
};
use gpui_component::scroll::ScrollableElement;

use super::panel::sign_and_words;
use crate::{
    files::{kind_icon, words::Kind},
    transfers,
    ui::{
        text::{number, size, t, t_with},
        theme::{colors, sizes},
    },
};

/// Nobody reads more, and a list of a million names would only cost time.
const MOST: usize = 5_000;
/// Names that will be left out come first, but not so many that they hide the rest.
const MOST_LEFT_OUT: usize = 20;
const LINE: Pixels = px(40.);
/// How far each folder moves its content to the right.
const STEP: f32 = 22.;

/// Everything the view needs, made before it opens.
pub struct Listing {
    lines: Vec<Line>,
    amount: Amount,
    /// Entries for which there was no room.
    more: usize,
    left_out: usize,
    is_locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    depth: usize,
    name: SharedString,
    kind: Kind,
    size: u64,
    /// Why it will not be extracted.
    problem: Option<&'static str>,
}

impl Listing {
    /// Takes a moment for a large archive, so not in the window's thread.
    pub fn of(contents: &Contents) -> Self {
        let left_out = contents.problems.iter().take(MOST_LEFT_OUT).map(|(name, code)| Line {
            depth: 0,
            name: name.clone().into(),
            kind: Kind::Other,
            size: 0,
            problem: Some(code),
        });
        let mut lines: Vec<_> = left_out.collect();
        // The path and depth of folders and files that still have to be listed, the next one last.
        let mut waiting = vec![(String::new(), 0, None)];
        while let Some((path, depth, line)) = waiting.pop() {
            if lines.len() >= MOST {
                break;
            }
            let is_folder = line.as_ref().is_none_or(|line: &Line| line.kind == Kind::Folder);
            lines.extend(line);
            let items = contents.children(&path).filter(|_| is_folder).unwrap_or_default();
            let order = sort_items(items, SortOrder::default(), &|| false).unwrap_or_default();
            for item in order.iter().rev().filter_map(|at| items.get(*at)) {
                let size = if item.kind == ItemKind::File { item.size } else { 0 };
                let line = Line { depth, name: item.name.clone().into(), kind: Kind::of(item), size, problem: None };
                waiting.push((inside(&path, &item.name), depth + 1, Some(line)));
            }
        }
        let amount = contents.amount("");
        let left_out = contents.problems.len();
        let all = (amount.files + amount.folders) as usize + left_out;
        Self { more: all - lines.len().min(all), lines, amount, left_out, is_locked: contents.is_locked }
    }

    /// Such as "12 files, 2 folders, 3 MB when extracted".
    pub fn facts(&self) -> String {
        let count = |count: u64, one, many| match count {
            0 => None,
            1 => Some(t(one).to_owned()),
            count => Some(t_with(many, number(count as usize))),
        };
        let facts = [
            count(self.amount.files, "preview.archive.one_file", "preview.archive.files"),
            count(self.amount.folders, "preview.archive.one_folder", "preview.archive.folders"),
            (self.amount.bytes > 0).then(|| t_with("preview.archive.unpacked", size(self.amount.bytes))),
            self.is_locked.then(|| t("preview.archive.locked").into()),
            (self.left_out > 0).then(|| t_with("preview.archive.left_out", number(self.left_out))),
        ];
        facts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

pub struct ArchiveView {
    pub listing: Listing,
    scroll: UniformListScrollHandle,
}

impl ArchiveView {
    pub fn new(listing: Listing) -> Self {
        Self { listing, scroll: UniformListScrollHandle::new() }
    }

    fn count(&self) -> usize {
        self.listing.lines.len() + usize::from(self.listing.more > 0)
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (now, height) = (-handle.offset().y, handle.bounds().size.height);
        let most = (LINE * self.count() as f32 - height).max(px(0.));
        let to = match key {
            "up" => now - LINE,
            "down" => now + LINE,
            "pageup" => now - (height - LINE).max(LINE),
            "pagedown" => now + (height - LINE).max(LINE),
            "home" => px(0.),
            "end" => most,
            _ => return false,
        };
        handle.set_offset(point(px(0.), -to.clamp(px(0.), most)));
        cx.notify();
        true
    }

    fn draw_line(&self, at: usize, cx: &App) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let row =
            div().id(("preview-entry", at)).role(Role::ListItem).w_full().h(LINE).px(px(18.)).flex().items_center();
        let Some(line) = self.listing.lines.get(at) else {
            let more = t_with("preview.archive.more", number(self.listing.more));
            return row.aria_label(more.clone()).text_color(colors.muted).child(more);
        };
        let end = match line.problem {
            Some(code) => transfers::error(code).to_owned(),
            None if line.kind == Kind::Folder => String::new(),
            None => size(line.size),
        };
        row.aria_label(format!("{}, {end}", line.name))
            .gap(px(12.))
            .pl(px(18. + STEP * line.depth.min(12) as f32))
            .child(div().flex_none().child(kind_icon(line.kind, 28., cx)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .truncate()
                    .when(line.kind == Kind::Folder, |name| name.font_weight(FontWeight(600.)))
                    .child(line.name.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(sizes(cx).text - 1.))
                    .text_color(if line.problem.is_some() { colors.danger } else { colors.muted })
                    .child(end),
            )
    }
}

impl Render for ArchiveView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.count() == 0 {
            return sign_and_words("archive", t("files.empty.archive"), cx).id("preview-empty").into_any_element();
        }
        let lines = cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range.map(|at| this.draw_line(at, cx)).collect::<Vec<_>>()
        });
        div()
            .id("preview-archive")
            .debug_selector(|| "preview-archive".into())
            .role(Role::List)
            .aria_label(t("preview.archive"))
            .relative()
            .size_full()
            .child(uniform_list("preview-entries", self.count(), lines).track_scroll(&self.scroll).size_full())
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/archive.rs"]
mod tests;
