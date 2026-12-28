//! Selecting letters on the pages with the mouse, and copying them.

use std::{collections::HashMap, rc::Rc};

use gpui::{
    Context, CursorStyle, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Stateful,
    Window, canvas, div, prelude::*, px,
};

use super::{
    letters::{Letters, Place, Selection},
    pages::PagesView,
    panel::{self, Kind},
};
use crate::app::{Backend, Command};

/// The part of the way outside the panel that is scrolled with each drawing.
const FOLLOW: f64 = 0.15;
const FASTEST: f64 = 60.;

impl PagesView {
    pub fn has_selection(&self) -> bool {
        self.selection.is_some_and(|selection| !selection.is_empty())
    }

    /// Copies what is selected. Pages that nobody has seen yet are read first.
    pub fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|selection| !selection.is_empty()) else { return };
        let (pages, media) = (self.pages.clone(), Backend::engine(cx).media);
        let known: HashMap<usize, Rc<Letters>> =
            self.letters.iter().map(|(page, letters)| (*page, letters.clone())).collect();
        self.copying = Some(cx.spawn_in(window, async move |this, cx| {
            let mut parts = Vec::new();
            for page in selection.pages() {
                let Some((from, to)) = selection.on(page) else { continue };
                let letters = match known.get(&page) {
                    Some(letters) => letters.clone(),
                    None => {
                        // Without a thread or an answer this page is left out.
                        let Ok(reading) = media.letters(&pages, page) else { continue };
                        Rc::new(Letters::new(reading.next().await.unwrap_or_default()))
                    }
                };
                parts.push(letters.text_between(from, to));
            }
            let text = parts.join("\n");
            // The preview may be closed by now. Then nobody waits for the text.
            let _ = this.update_in(cx, |this, window, cx| {
                this.copying = None;
                let key = if text.trim().is_empty() { "preview.no_letters" } else { "preview.copied" };
                if !text.trim().is_empty() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
                let run = this.run.clone();
                window.defer(cx, move |window, cx| run(Command::Tell(key), window, cx));
            });
        }));
    }

    /// The letter that is nearest to a point of the panel.
    fn letter_at(&self, at: Point<Pixels>) -> Option<Place> {
        let width = self.width();
        let y = self.scrolled + f64::from(at.y);
        let page = self.paper.at(y, width);
        let (page_width, height) = self.paper.size(page, width);
        let x = f64::from(at.x) - f64::from(self.body.width) / 2. + page_width / 2. + self.aside;
        let (x, y) = (x / page_width, (y - self.paper.top(page, width)) / height);
        let (line, letter) = self.letters.get(&page)?.nearest(x as f32, y as f32, (height / page_width) as f32)?;
        Some((page, line, letter))
    }

    /// The end of the selection goes to the pointer. Scrolls when that is outside.
    fn select_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let (Some(place), Some(selection)) = (self.letter_at(at), &mut self.selection)
            && selection.to != place
        {
            selection.to = place;
            cx.notify();
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = event.position - panel::body(Kind::Wide, window).origin;
        let place = self.letter_at(at);
        self.selection = place.map(|place| match (self.selection, event.click_count) {
            (Some(old), 1) if event.modifiers.shift => Selection { from: old.from, to: place },
            (_, 1) => Selection { from: place, to: place },
            (_, clicks) => {
                let (page, line, letter) = place;
                let part = match self.letters.get(&page) {
                    Some(letters) if clicks == 2 => letters.word(line, letter),
                    _ => 0..usize::MAX,
                };
                Selection { from: (page, line, part.start), to: (page, line, part.end) }
            }
        });
        // A word or a line stays as it is when the hand shakes.
        self.selecting = (event.click_count == 1).then_some(at);
        cx.notify();
    }

    /// Goes on while the button is held outside the panel.
    fn follow_pointer(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(at) = self.selecting else { return };
        let outside = |at: Pixels, room: Pixels| f64::from(at.min(px(0.)) + (at - room).max(px(0.)));
        let (x, y) = (outside(at.x, self.body.width), outside(at.y, self.body.height));
        if (x, y) == (0., 0.) {
            return;
        }
        let before = (self.scrolled, self.aside);
        let speed = |way: f64| (way * FOLLOW).clamp(-FASTEST, FASTEST);
        self.scroll_by(speed(x), speed(y), cx);
        self.select_to(at, cx);
        if before != (self.scrolled, self.aside) {
            window.request_animation_frame();
        }
    }

    /// Lies below the pages and hears the mouse, also outside while the button is held.
    pub(super) fn select_area(&mut self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.follow_pointer(window, cx);
        let area = div()
            .id("preview-letters")
            .absolute()
            .inset_0()
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press));
        if self.selecting.is_none() {
            return area;
        }
        let (moved, ended) = (cx.weak_entity(), cx.weak_entity());
        let origin = panel::body(Kind::Wide, window).origin;
        area.child(canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                    // The preview may be closed by now.
                    let _ = moved.update(cx, |this, cx| {
                        let at = event.position - origin;
                        // The button may have been let go outside the window.
                        this.selecting = event.dragging().then_some(at);
                        if event.dragging() {
                            this.select_to(at, cx);
                        }
                        cx.notify();
                    });
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    let _ = ended.update(cx, |this, cx| {
                        this.selecting = None;
                        cx.notify();
                    });
                });
            },
        ))
    }
}
