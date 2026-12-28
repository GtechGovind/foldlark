//! Text of any size. It holds only the rows around the visible ones and asks for others while scrolling.

use backend_core::preview::Encoding;
use backend_engine::media::{OpenText, Row, Rows, RowsWanted};
use gpui::{
    App, Axis, Context, IntoElement, Pixels, Render, Role, ScrollEvent, SharedString, Task, Window, div, font,
    prelude::*, px, text,
};
use gpui_component::scroll::Scrollbar;

use super::{
    panel::{self, Kind},
    scroll_bar::Bar,
};
use crate::{
    app::Backend,
    ui::{
        text::t,
        theme::{MONO, colors},
    },
};

/// Space for the line numbers, between them and the text, and beside the scroll bar.
const NUMBERS: Pixels = px(44.);
const GAP: Pixels = px(22.);
const RIGHT: Pixels = px(20.);
/// More rows are asked for when fewer than this are left outside the panel.
const ROWS_LEFT: usize = 100;
/// Height given to the scroll bar for text that is not all in memory.
const LONG: Pixels = px(100_000.);

pub struct TextView {
    text: OpenText,
    rows: Vec<Row>,
    from_start: bool,
    to_end: bool,
    /// Pixels of `rows` above the panel.
    scrolled: Pixels,
    /// Letters that fit in a row now, and when `rows` were cut.
    columns: usize,
    cut_for: usize,
    height: Pixels,
    letter: Pixels,
    /// How high a row is.
    row: Pixels,
    /// The place and number of a line, to count others from.
    known: (u64, u64),
    bar: Bar,
    /// One read at a time. The newest place to go to waits, so dragging never starves.
    reading: Option<Task<()>>,
    next: Option<u64>,
    problem: Option<&'static str>,
}

/// How large the letters are, and how high a row is.
pub fn letters(cx: &App) -> (Pixels, Pixels) {
    let size = Backend::engine(cx).settings.read(|settings| settings.code_text_size).clamp(8, 40);
    (px(f32::from(size)), px((f32::from(size) * 1.8).round()))
}

/// How many letters fit in a row.
pub fn columns(width: Pixels, window: &Window, cx: &App) -> usize {
    let size = letters(cx).0;
    let text = window.text_system();
    // Without the font a normal width is close enough.
    let letter = text.em_advance(text.resolve_font(&font(MONO)), size).unwrap_or(size * 0.6).max(px(1.));
    (((width - NUMBERS - GAP - RIGHT) / letter).floor() as usize).max(8)
}

impl TextView {
    pub fn new(text: OpenText, rows: Rows, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let body = panel::body(Kind::Text, window).size;
        let columns = columns(body.width, window, cx);
        let (letter, row) = letters(cx);
        Self {
            text,
            rows: rows.rows,
            from_start: rows.from_start,
            to_end: rows.to_end,
            scrolled: px(0.),
            columns,
            cut_for: columns,
            height: body.height,
            letter,
            row,
            known: (0, 1),
            bar: Bar::new(Axis::Vertical),
            reading: None,
            next: None,
            problem: None,
        }
    }

    pub fn encoding(&self) -> Encoding {
        self.text.encoding()
    }

    /// Why the text can no longer be read.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    /// Bytes of the file.
    pub fn bytes(&self) -> u64 {
        self.text.size()
    }

    /// Whether all of it is in memory.
    pub fn is_whole(&self) -> bool {
        self.from_start && self.to_end
    }

    /// How many lines it has, if they are all here to be counted.
    pub fn lines(&self) -> Option<u64> {
        self.rows.iter().rev().find_map(|row| row.number).filter(|_| self.is_whole())
    }

    /// All that is in memory, with the lines whole again.
    pub fn all(&self) -> String {
        let mut all = String::new();
        for (at, row) in self.rows.iter().enumerate() {
            if at > 0 && self.rows[at - 1].position != row.position {
                all.push('\n');
            }
            all.push_str(&row.text);
        }
        all
    }

    pub fn resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = panel::body(Kind::Text, window).size;
        self.height = body.height;
        self.columns = columns(body.width, window, cx);
        self.scroll_to(self.scrolled, cx);
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let page = (self.height - self.row).max(self.row);
        match key {
            "up" => self.scroll_to(self.scrolled - self.row, cx),
            "down" => self.scroll_to(self.scrolled + self.row, cx),
            "pageup" => self.scroll_to(self.scrolled - page, cx),
            "pagedown" => self.scroll_to(self.scrolled + page, cx),
            "home" => self.go_to(0, cx),
            "end" => self.go_to(self.text.size(), cx),
            _ => return false,
        }
        true
    }

    fn top(&self) -> usize {
        (self.scrolled / self.row) as usize
    }

    fn most(&self) -> Pixels {
        (self.row * self.rows.len() as f32 - self.height).max(px(0.))
    }

    fn scroll_to(&mut self, scrolled: Pixels, cx: &mut Context<Self>) {
        self.scrolled = scrolled.clamp(px(0.), self.most());
        let top = self.top();
        let below = self.rows.len().saturating_sub(top + (self.height / self.row) as usize);
        let needs_more = self.cut_for != self.columns
            || (!self.from_start && top < ROWS_LEFT)
            || (!self.to_end && below < ROWS_LEFT);
        // What is being read now may already have them.
        if needs_more && self.reading.is_none() {
            self.read(None, cx);
        }
        cx.notify();
    }

    /// Goes to the line that holds this byte, at once when it is in memory.
    fn go_to(&mut self, position: u64, cx: &mut Context<Self>) {
        let after_first = self.from_start || self.rows.first().is_some_and(|row| row.position <= position);
        let before_last = self.to_end || self.rows.last().is_some_and(|row| position < row.position);
        if self.reading.is_none() && self.cut_for == self.columns && after_first && before_last {
            self.scroll_to(self.row * self.row_at(position) as f32, cx);
        } else {
            self.read(Some(position), cx);
        }
    }

    /// The first row of the line that holds this byte.
    fn row_at(&self, position: u64) -> usize {
        let after = self.rows.partition_point(|row| row.position <= position);
        let line = self.rows.get(after.saturating_sub(1)).map_or(0, |row| row.position);
        self.rows.partition_point(|row| row.position < line)
    }

    /// Reads the rows around `go` and goes there, or those around the first visible row.
    fn read(&mut self, go: Option<u64>, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.next = go.or(self.next);
            return;
        }
        let Some(position) = go.or_else(|| Some(self.rows.get(self.top())?.position)) else { return };
        let wanted = RowsWanted { position, columns: self.columns, known: self.known };
        let reading = Backend::engine(cx).media.rows(self.text.clone(), wanted);
        self.reading = Some(cx.spawn(async move |this, cx| {
            let rows = match &reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            // An error means that the preview has closed.
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                match rows {
                    Ok(rows) => this.take(rows, wanted, go.is_some(), cx),
                    Err(code) => this.problem = Some(code),
                }
                cx.notify();
            });
        }));
    }

    /// Replaces the rows, and keeps the same line at the top unless it should `go` somewhere.
    fn take(&mut self, rows: Rows, wanted: RowsWanted, go: bool, cx: &mut Context<Self>) {
        let top = self.top();
        let (position, row_of_line, rest) = match self.rows.get(top) {
            Some(row) if !go => {
                let row_of_line = (top - self.row_at(row.position)) * self.cut_for / wanted.columns;
                (row.position, row_of_line, self.scrolled - self.row * top as f32)
            }
            _ => (wanted.position, 0, px(0.)),
        };
        let has_it = rows.rows.first().is_some_and(|row| row.position <= position)
            && rows.rows.last().is_some_and(|row| position <= row.position);
        if !go && position != wanted.position && !has_it {
            // Scrolled away since it was asked for.
            let next = self.next.take();
            return self.read(next, cx);
        }
        self.cut_for = wanted.columns;
        (self.rows, self.from_start, self.to_end) = (rows.rows, rows.from_start, rows.to_end);
        if let Some((position, number)) = self.rows.iter().find_map(|row| Some((row.position, row.number?))) {
            self.known = (position, number);
        }
        let first = self.row_at(position);
        let line = self.rows.get(first).map(|row| row.position);
        let in_line =
            self.rows[first.min(self.rows.len())..].iter().take_while(|row| Some(row.position) == line).count();
        let row = first + row_of_line.min(in_line.saturating_sub(1));
        self.scroll_to(self.row * row as f32 + rest, cx);
        if let Some(next) = self.next.take() {
            self.go_to(next, cx);
        }
    }

    /// Follows the scroll bar, or tells it where the text is.
    fn follow_bar(&mut self, window: &Window, cx: &mut Context<Self>) {
        let whole = self.from_start && self.to_end;
        if let Some(part) = self.bar.take_drag() {
            if whole {
                self.scroll_to(self.most() * part, cx);
            } else {
                self.go_to((self.text.size() as f64 * f64::from(part)) as u64, cx);
            }
        }
        // While going somewhere it stays where the user put it.
        if self.next.is_some() || self.reading.is_some() && !whole {
            return;
        }
        let at_end = self.to_end && self.scrolled >= self.most();
        let position = self.rows.get(self.top()).map_or(0, |row| row.position);
        let (height, part) = match whole {
            true => (self.row * self.rows.len() as f32, self.scrolled / self.most().max(px(1.))),
            false if at_end => (LONG, 1.),
            false => (LONG, (position as f64 / self.text.size().max(1) as f64) as f32),
        };
        self.bar.set(panel::body(Kind::Text, window), height, part);
    }
}

impl Render for TextView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_bar(window, cx);
        let colors = colors(cx);
        let top = self.top();
        let count = (self.height / self.row) as usize + 2;
        let rows = self.rows.iter().enumerate().skip(top).take(count).map(|(index, row)| {
            let text = SharedString::from(row.text.clone());
            div()
                .id(("preview-row", index))
                .role(Role::Paragraph)
                .aria_label(text.clone())
                .absolute()
                .top(self.row * index as f32 - self.scrolled)
                .left_0()
                .w_full()
                .h(self.row)
                .flex()
                .whitespace_nowrap()
                .child(
                    div()
                        .w(NUMBERS)
                        .flex_none()
                        .mr(GAP)
                        .text_right()
                        .text_color(colors.muted)
                        .children(row.number.map(|number| number.to_string())),
                )
                .child(text)
        });
        div()
            .id("preview-text")
            .role(Role::Document)
            .aria_label(t("preview.text"))
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(MONO)
            .text_size(self.letter)
            .line_height(self.row)
            .text_color(colors.text)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                this.scroll_to(this.scrolled - event.delta.pixel_delta(this.row).y, cx);
                cx.stop_propagation();
            }))
            .children(rows)
            .when(self.rows.is_empty(), |view| {
                view.flex().items_center().justify_center().text_color(colors.muted).child(text!(t("preview.empty")))
            })
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.bar)))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/text.rs"]
mod tests;
