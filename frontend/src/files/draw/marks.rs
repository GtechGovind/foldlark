//! Signs in the columns: what is new, what is large, and what kind it is. Each has a colour, but its shape says it too.

use backend_core::{
    items::{Item, SortBy, day_of},
    settings::ColumnId,
};
use gpui::{AnyElement, Div, IntoElement, ParentElement, Rgba, Styled, div, prelude::FluentBuilder, px};

use crate::files::{
    FolderView,
    draw::items::Frame,
    words::{Kind, KindLook},
};
use crate::ui::icons::icon;

/// From this size on, a file is large.
const LARGE: u64 = 1 << 30;
/// The sign, and the room between it and the text.
const SIGN: f32 = 14.;
const ROOM: f32 = 6.;

#[derive(Clone, Copy)]
pub struct Mark {
    color: Rgba,
    /// The icon before the text.
    sign: &'static str,
}

impl FolderView {
    /// One cell of a row, with its sign when this item stands out.
    pub(in crate::files) fn marked(
        &self,
        cell: Div,
        by: SortBy,
        item: &Item,
        text: String,
        frame: &Frame,
    ) -> AnyElement {
        let Some(mark) = self.mark(by, item, frame) else { return cell.child(text).into_any_element() };
        cell.flex()
            .items_center()
            .gap(px(ROOM))
            .text_color(frame.colors.text)
            .when(by == SortBy::Size, |cell| cell.justify_end())
            .child(icon(mark.sign, px(SIGN)).flex_none().text_color(mark.color))
            .child(div().min_w_0().truncate().child(text))
            .into_any_element()
    }

    /// `None` when the user does not want it, or this item is nothing special.
    fn mark(&self, by: SortBy, item: &Item, frame: &Frame) -> Option<Mark> {
        let day = |time| day_of(time, self.clock_offset);
        if !self.has_marks(by) {
            return None;
        }
        match by {
            SortBy::Date => {
                let is_new = item.modified.is_some_and(|date| day(date) == day(frame.now));
                is_new.then_some(Mark { color: frame.colors.accent_text, sign: "clock" })
            }
            SortBy::Size => (item.size >= LARGE).then_some(Mark { color: frame.colors.accent_text, sign: "storage" }),
            _ => {
                let kind = Kind::of(item);
                Some(Mark { color: kind.color(&frame.colors), sign: sign(kind) })
            }
        }
    }

    fn has_marks(&self, by: SortBy) -> bool {
        match by {
            SortBy::Name => false,
            SortBy::Date => self.chosen.mark_new,
            SortBy::Size => self.chosen.mark_large,
            SortBy::Type => self.chosen.mark_types,
        }
    }

    /// The room that signs may take in this column.
    pub(in crate::files) fn sign_width(&self, id: &ColumnId) -> f32 {
        let has_signs = *id == ColumnId::Git || id.sorts().is_some_and(|by| self.has_marks(by));
        if has_signs { SIGN + ROOM } else { 0. }
    }
}

/// No two kinds that look alike in colour have the same sign.
fn sign(kind: Kind) -> &'static str {
    match kind {
        Kind::Folder => "folder",
        Kind::Image => "image",
        Kind::Video => "play",
        Kind::Sound => "play-mark",
        Kind::Archive => "zip",
        Kind::App => "window",
        Kind::Code => "code",
        Kind::Sheet => "grid",
        Kind::Slides => "monitor",
        Kind::Pdf => "file",
        Kind::Document => "edit",
        Kind::Text => "list",
        Kind::Other => "help",
    }
}
