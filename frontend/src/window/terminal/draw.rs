//! Draws the terminal: a head with its buttons, and below it the letters, each in its own place.

use std::ops::Range;

use backend_core::actions::ActionId;
use backend_engine::terminal::{Cell, Color, Cursor, Look, Screen};
use gpui::{
    App, Bounds, Context, ElementInputHandler, Entity, FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, Render, Rgba, Role, SharedString, StatefulInteractiveElement, Styled,
    TextAlign, TextRun, UnderlineStyle, Window, canvas, div, fill, font, point, px, rgb, size,
};
use gpui_component::live_region::LiveRegion;

use super::{Grid, TerminalView, Wants, part_of};
use crate::ui::{
    controls::{icon_button, with_shortcut},
    text::t,
    theme::{MONO, colors, mix, sizes, terminal_colors},
};

/// How much of its colour stays behind a letter, so that the letter can still be read.
const BEHIND: f32 = 0.35;
/// Of the end of the output, for a screen reader.
const SPOKEN_LINES: usize = 3;

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let hide = icon_button(
            "hide-terminal",
            "chevron-down",
            with_shortcut(t("window.terminal.hide"), ActionId::ShowTerminal, cx),
        )
        .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Hide)));
        let end = icon_button("end-terminal", "close", t("window.terminal.end"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::End)));
        let head = div()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .pl(px(12.))
            .pr(px(4.))
            .text_color(colors.muted)
            .font_weight(FontWeight(620.))
            .child(div().flex_1().child(t("window.terminal")))
            .child(hide)
            .child(end);
        let (view, painted) = (cx.entity(), cx.entity());
        let letters = canvas(
            move |bounds, window, cx| view.update(cx, |this, cx| this.lay_out(bounds, window, cx)),
            move |bounds, shown, window, cx| shown.paint(&painted, bounds, window, cx),
        );
        let waiting = (!self.has_begun).then(|| {
            div().absolute().top_0().left(px(12.)).text_color(colors.muted).child(t("window.terminal.starting"))
        });
        let spoken = self.terminal.look(last_lines);
        div()
            .id("terminal")
            .debug_selector(|| "terminal".into())
            .track_focus(&self.focus)
            .role(Role::Terminal)
            .aria_label(t("window.terminal"))
            .aria_description(spoken.clone())
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(14.))
            .overflow_hidden()
            .bg(colors.background)
            .child(head)
            .child(
                div()
                    .id("terminal-letters")
                    .debug_selector(|| "terminal-letters".into())
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pl(px(12.))
                    .pr(px(8.))
                    .pb(px(8.))
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::menu))
                    .on_mouse_move(cx.listener(Self::mouse_moved))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_scroll(cx.listener(Self::wheel))
                    .child(letters.size_full())
                    .children(waiting),
            )
            .child(LiveRegion::new("terminal-output", spoken).absolute().size_0().overflow_hidden())
    }
}

/// What came last above the line of the cursor.
fn last_lines(screen: &Screen) -> SharedString {
    let end = screen.history() + screen.cursor().unwrap_or_default().row;
    let lines = (0..end).rev().take(50).map(|at| screen.text(at, 0..usize::MAX)).filter(|line| !line.is_empty());
    let mut lines: Vec<String> = lines.take(SPOKEN_LINES).collect();
    lines.reverse();
    lines.join("\n").into()
}

/// Letters of the same look that stand beside each other.
struct Piece {
    at: Cursor,
    text: String,
    /// How many places it takes.
    width: usize,
    look: Look,
}

/// Everything of one frame.
struct Shown {
    grid: Grid,
    pieces: Vec<Piece>,
    /// The row on screen and its columns.
    selected: Vec<(usize, Range<usize>)>,
    cursor: Option<Cursor>,
    composing: String,
    text_size: Pixels,
}

impl TerminalView {
    fn lay_out(&mut self, bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Shown {
        let text = window.text_system();
        let text_size = px(sizes(cx).text - 1.);
        let width = text.em_advance(text.resolve_font(&font(MONO)), text_size).unwrap_or(text_size * 0.6).max(px(1.));
        self.fit(bounds, size(width, (text_size * 1.4).round()));
        let Grid { first, rows, columns, .. } = self.grid;
        let rows = usize::from(rows);
        let selected = self.selection().map(|(start, end)| {
            let rows = (start.row.max(first)..=end.row).take_while(|row| *row < first + rows);
            let part = |row: usize| {
                let part = part_of(row, start, end);
                (row - first, part.start..part.end.min(usize::from(columns)))
            };
            rows.map(part).collect()
        });
        self.terminal.look(|screen| {
            let cursor = screen.cursor().map(|cursor| Cursor { row: cursor.row + screen.history(), ..cursor });
            let on_screen = |cursor: &Cursor| (first..first + rows).contains(&cursor.row);
            Shown {
                grid: self.grid,
                pieces: (0..rows)
                    .filter_map(|row| Some((row, screen.line(first + row)?)))
                    .flat_map(|(row, line)| pieces(row, &line[..line.len().min(usize::from(columns))]))
                    .collect(),
                selected: selected.unwrap_or_default(),
                cursor: cursor.filter(on_screen).map(|cursor| Cursor { row: cursor.row - first, ..cursor }),
                composing: self.composing.clone(),
                text_size,
            }
        })
    }
}

/// Cuts a line where the look changes. Letters that are not plain stand alone, so that each is in its place.
fn pieces(row: usize, line: &[Cell]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut is_plain = false;
    for (column, cell) in line.iter().enumerate() {
        if cell.is_right_half {
            if let Some(piece) = pieces.last_mut() {
                piece.width += 1;
            }
            continue;
        }
        let was_plain = std::mem::replace(&mut is_plain, cell.letter.is_ascii() && cell.marks.is_none());
        match pieces.last_mut().filter(|piece| was_plain && is_plain && piece.look == cell.look) {
            Some(piece) => {
                piece.text.push(cell.letter);
                piece.width += 1;
            }
            None => {
                let mut text = String::from(cell.letter);
                text.extend(cell.marks.as_deref());
                pieces.push(Piece { at: Cursor { column, row }, text, width: 1, look: cell.look });
            }
        }
    }
    let is_empty = |piece: &Piece| {
        let Look { back, is_inverse, is_underlined, .. } = piece.look;
        piece.text.trim().is_empty() && back == Color::Own && !is_inverse && !is_underlined
    };
    pieces.retain(|piece| !is_empty(piece));
    pieces
}

/// The colours of a letter and of what is behind it.
fn paints(look: Look, cx: &App) -> (Rgba, Option<Rgba>) {
    let (own, named) = (colors(cx), terminal_colors(cx));
    let color = |color| match color {
        Color::Own => None,
        Color::Named(at) => named.get(usize::from(at)).copied(),
        Color::Rgb(red, green, blue) => Some(rgb(u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue))),
    };
    let front = color(look.color).unwrap_or(own.text);
    // Our own colours are made for text, so behind other text only a part of them can be shown.
    let back = color(look.back).map(|back| match look.back {
        Color::Named(_) => mix(back, own.background, BEHIND),
        _ => back,
    });
    if look.is_inverse { (back.unwrap_or(own.background), Some(front)) } else { (front, back) }
}

impl Shown {
    fn paint(self, view: &Entity<TerminalView>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let colors = colors(cx);
        let focus = view.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
        let cell = self.grid.cell;
        let at = |cursor: Cursor| -> Point<Pixels> {
            bounds.origin + point(cell.width * cursor.column as f32, cell.height * cursor.row as f32)
        };
        let area = |cursor: Cursor, width: usize| Bounds {
            origin: at(cursor),
            size: size(cell.width * width as f32, cell.height),
        };
        for piece in &self.pieces {
            if let (_, Some(back)) = paints(piece.look, cx) {
                window.paint_quad(fill(area(piece.at, piece.width), back));
            }
        }
        for (row, columns) in self.selected {
            window.paint_quad(fill(area(Cursor { column: columns.start, row }, columns.len()), colors.selected));
        }
        let has_keyboard = focus.is_focused(window) && window.is_window_active();
        if let Some(cursor) = self.cursor {
            // A thin line, which leaves the letter as it is. It is quieter while the keyboard is elsewhere.
            let mark = Bounds { size: size(px(2.), cell.height), ..area(cursor, 1) };
            window.paint_quad(fill(mark, if has_keyboard { colors.accent_text } else { colors.muted }));
        }
        for piece in self.pieces {
            let (front, _) = paints(piece.look, cx);
            write(&piece.text, piece.look, front, at(piece.at), (self.text_size, cell), window, cx);
        }
        if let Some(cursor) = self.cursor.filter(|_| !self.composing.is_empty()) {
            // Over what is there, until the input method is done.
            let width = self.composing.chars().count() * 2;
            window.paint_quad(fill(area(cursor, width), colors.panel));
            let look = Look { is_underlined: true, ..Look::default() };
            let line = shape(&self.composing, look, colors.text, (self.text_size, None), window);
            // Without its letters, the input method still shows them itself.
            let _ = line.paint(at(cursor), cell.height, TextAlign::Left, None, window, cx);
        }
    }
}

fn write(
    text: &str,
    look: Look,
    color: Rgba,
    at: Point<Pixels>,
    (text_size, cell): (Pixels, gpui::Size<Pixels>),
    window: &mut Window,
    cx: &mut App,
) {
    // Only plain letters are as wide as one place in every font.
    let width = text.is_ascii().then_some(cell.width);
    let line = shape(text, look, color, (text_size, width), window);
    // A letter that cannot be drawn is missing for one frame. Nothing else depends on it.
    let _ = line.paint(at, cell.height, TextAlign::Left, None, window, cx);
}

fn shape(
    text: &str,
    look: Look,
    color: Rgba,
    (text_size, width): (Pixels, Option<Pixels>),
    window: &Window,
) -> gpui::ShapedLine {
    let mut font = font(MONO);
    if look.is_bold {
        font.weight = FontWeight::BOLD;
    }
    if look.is_italic {
        font.style = FontStyle::Italic;
    }
    let color = Hsla::from(color);
    let underline = look.is_underlined.then(|| UnderlineStyle { thickness: px(1.), color: Some(color), wavy: false });
    let run = TextRun { len: text.len(), font, color, background_color: None, underline, strikethrough: None };
    window.text_system().shape_line(text.to_owned().into(), text_size, &[run], width)
}

#[cfg(test)]
#[path = "../../../tests/unit/window/terminal/draw.rs"]
mod tests;
