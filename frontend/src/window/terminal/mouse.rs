//! Selects text with the mouse, scrolls, and opens the small menu.

use backend_engine::terminal::Cursor;
use gpui::{Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, Window, px};

use super::TerminalView;
use crate::menus::{self, Menu, Row};

/// Lines for one step of the wheel.
const STEP: f32 = 3.;

impl TerminalView {
    pub(super) fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let at = self.place_at(event.position);
        self.selected = Some(match (event.click_count, self.selected) {
            (2, _) => self.word_at(at),
            (3.., _) => [Cursor { column: 0, row: at.row }, Cursor { column: usize::from(self.grid.columns), ..at }],
            (_, Some([start, _])) if event.modifiers.shift => [start, at],
            _ => [at, at],
        });
        self.is_selecting = event.click_count == 1;
        cx.notify();
    }

    pub(super) fn mouse_moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_selecting || !event.dragging() {
            return;
        }
        // Beyond an edge, more lines come into view.
        let bounds = self.grid.bounds;
        if event.position.y < bounds.top() {
            self.scroll_by(1., cx);
        } else if event.position.y > bounds.bottom() {
            self.scroll_by(-1., cx);
        }
        let at = self.place_at(event.position);
        if let Some([_, end]) = &mut self.selected {
            *end = at;
        }
        cx.notify();
    }

    pub(super) fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    /// Everything around `at` up to the next empty places.
    fn word_at(&self, at: Cursor) -> [Cursor; 2] {
        self.terminal.look(|screen| {
            let letters: Vec<bool> = screen
                .line(at.row)
                .map(|line| line.iter().map(|cell| cell.is_right_half || !cell.letter.is_whitespace()).collect())
                .unwrap_or_default();
            // A point in the right half of a letter belongs to the place behind it.
            let mut from = at.column.min(letters.len());
            while from > 0 && letters[from - 1] {
                from -= 1;
            }
            let count = letters[from..].iter().take_while(|is_letter| **is_letter).count();
            [Cursor { column: from, ..at }, Cursor { column: from + count, ..at }]
        })
    }

    pub(super) fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = self.grid.cell.height.max(px(1.));
        let lines = match event.delta {
            gpui::ScrollDelta::Lines(lines) => lines.y * STEP,
            gpui::ScrollDelta::Pixels(pixels) => pixels.y / line,
        };
        if !self.terminal.look(|screen| screen.has_other()) {
            return self.scroll_by(lines, cx);
        }
        // An editor has nothing above its screen. It moves with the arrow keys.
        let codes = if lines > 0. { "\u{1b}[A" } else { "\u{1b}[B" };
        let count = lines.abs().ceil().min(20.) as usize;
        if count > 0 {
            self.type_text(&codes.repeat(count), cx);
        }
    }

    pub(super) fn menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let row = |icon, label, work: fn(&mut Self, &mut Context<Self>)| {
            let this = cx.weak_entity();
            Row::run(icon, label, move |_, cx| {
                // The terminal may have ended meanwhile.
                let _ = this.update(cx, work);
            })
        };
        let copy = Row {
            blocked: self.selection().is_none().then_some("menus.why.nothing_selected"),
            ..row("copy", "menus.terminal.copy", |this, cx| _ = this.copy(cx))
        };
        let menu = Menu::new(vec![vec![copy, row("paste", "menus.terminal.paste", Self::paste)]]);
        menus::open(menu, event.position, self.run.clone(), window, cx);
    }
}
