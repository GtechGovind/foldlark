//! A pen that rests over an item shows what is inside, without touching the screen.

use std::time::Duration;

use backend_core::items::ItemPath;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, anchored, deferred, div, point, px,
};

use crate::{
    files::{FolderView, words::size_of, words::type_of},
    preview::Cover,
    ui::theme::{colors, shadow},
};

/// A pen that only passes by shows nothing.
const REST: Duration = Duration::from_millis(500);
/// Windows does not say when the pen was lifted away. A hand is never this still.
const GONE: Duration = Duration::from_secs(8);
const WIDTH: f32 = 300.;
const HEIGHT: f32 = 200.;
const PADDING: f32 = 12.;
/// Between the tip of the pen and the card.
const AWAY: f32 = 18.;

#[derive(Default)]
pub struct Pen {
    /// The item under the pen, by its path, because rows can move.
    over: Option<ItemPath>,
    at: Point<Pixels>,
    card: Option<Card>,
    /// Shows the card or takes it away. Dropping it does neither.
    timer: Option<Task<()>>,
}

struct Card {
    name: SharedString,
    about: SharedString,
    cover: Entity<Cover>,
}

impl FolderView {
    /// For every move of the mouse or a pen. `is_pen` only while nothing touches the screen.
    pub(in crate::files) fn pen_moved(&mut self, at: Point<Pixels>, is_pen: bool, cx: &mut Context<Self>) {
        let row = if is_pen { self.row_at(at) } else { None };
        let Some((path, position)) = row.and_then(|(row, _)| {
            let position = self.rows.visible[row];
            Some((self.path(position)?, position))
        }) else {
            return self.pen_left(cx);
        };
        let pen = &mut self.pointer.pen;
        if pen.over.as_ref() == Some(&path) {
            if pen.card.is_some() {
                self.wait_for_pen(GONE, cx, |this, cx| this.pen_left(cx));
                return;
            }
            // It has not come to rest before this.
            pen.at = at;
        } else {
            self.pen_left(cx);
            (self.pointer.pen.over, self.pointer.pen.at) = (Some(path), at);
        }
        let item = self.rows.items[position].clone();
        let size = size_of(&item, self.total(position));
        self.wait_for_pen(REST, cx, move |this, cx| {
            let Some(path) = this.pointer.pen.over.clone() else { return };
            let cover = cx.new(|cx| Cover::new(8., cx));
            // Reading a file that is only in the cloud would fetch it.
            if !item.cloud_only {
                cover.update(cx, |cover, cx| cover.show(&path, item.kind, item.modified, cx));
            }
            let about = [type_of(&item), size].into_iter().filter(|text| !text.is_empty());
            let about = about.collect::<Vec<_>>().join(", ").into();
            this.pointer.pen.card = Some(Card { name: item.name.clone().into(), about, cover });
            this.wait_for_pen(GONE, cx, |this, cx| this.pen_left(cx));
            cx.notify();
        });
    }

    /// Also for a click or a key, which mean that the user goes on.
    pub(in crate::files) fn pen_left(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pointer.pen).card.is_some() {
            cx.notify();
        }
    }

    fn wait_for_pen(
        &mut self,
        time: Duration,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        self.pointer.pen.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            // The pane may be closed by now.
            let _ = this.update(cx, then);
        }));
    }

    pub(in crate::files) fn pen_card(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let pen = &self.pointer.pen;
        let card = pen.card.as_ref()?;
        let colors = colors(cx);
        let shown = div()
            .id("pen-card")
            .debug_selector(|| "pen-card".into())
            .role(Role::Tooltip)
            .aria_label(card.name.clone())
            .w(px(WIDTH))
            .p(px(PADDING))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .text_color(colors.text)
            .child(div().w_full().h(px(HEIGHT)).child(card.cover.clone()))
            .child(div().pt(px(10.)).truncate().child(card.name.clone()))
            .child(div().truncate().text_color(colors.muted).child(card.about.clone()));
        let at = pen.at + point(px(AWAY), px(AWAY));
        Some(deferred(anchored().position(at).snap_to_window().child(shown)).into_any_element())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/input/pen.rs"]
mod tests;
