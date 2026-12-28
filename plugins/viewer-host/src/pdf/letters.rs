//! Follows the content of a page and notes which letters are where.

use std::{collections::HashMap, rc::Rc};

use plugin_api::viewer::Line;

use super::{
    font::Font,
    object::{Dict, Object, Reader},
    store::{Page, Store},
};

/// More letters are not read from one page.
const MOST: usize = 200_000;
/// Drawings in drawings.
const DEEPEST: u32 = 12;

/// How a place is moved, turned and made larger, as PDF writes it.
type Matrix = [f64; 6];

const SAME: Matrix = [1., 0., 0., 1., 0., 0.];

/// `first`, and then `second`.
fn joined(first: &Matrix, second: &Matrix) -> Matrix {
    let ([a, b, c, d, e, f], [g, h, i, j, k, l]) = (*first, *second);
    [a * g + b * i, a * h + b * j, c * g + d * i, c * h + d * j, e * g + f * i + k, e * h + f * j + l]
}

fn apply(matrix: &Matrix, x: f64, y: f64) -> (f64, f64) {
    (x * matrix[0] + y * matrix[2] + matrix[4], x * matrix[1] + y * matrix[3] + matrix[5])
}

/// The letters of a page in the order in which they are drawn, which is nearly always the one of reading.
pub fn read(page: &Page, store: &Store) -> Vec<Line> {
    let [left, bottom, right, top] = page.area;
    let (width, height) = (right - left, top - bottom);
    // To the page as it is shown, from 0 to 1, with its beginning at the top.
    let upright = [1. / width, 0., 0., -1. / height, -left / width, top / height];
    let turned: Matrix = match page.turns {
        1 => [0., 1., -1., 0., 1., 0.],
        2 => [-1., 0., 0., -1., 1., 1.],
        3 => [0., -1., 1., 0., 0., 1.],
        _ => SAME,
    };
    let shape = if page.turns % 2 == 0 { width / height } else { height / width };
    let mut reader = Letters { store, fonts: HashMap::new(), lines: Vec::new(), count: 0, shape: shape as f32 };
    reader.follow(&store.content(page), &page.resources, State::new(joined(&upright, &turned)), 0);
    reader.lines.retain(|line| !line.text.trim().is_empty());
    reader.lines
}

#[derive(Clone)]
struct State {
    page: Matrix,
    font: Option<Rc<Font>>,
    size: f64,
    between_letters: f64,
    between_words: f64,
    /// 1 is normal.
    stretch: f64,
    row: f64,
    raised: f64,
}

impl State {
    fn new(page: Matrix) -> Self {
        Self { page, font: None, size: 1., between_letters: 0., between_words: 0., stretch: 1., row: 0., raised: 0. }
    }
}

struct Letters<'a> {
    store: &'a Store,
    fonts: HashMap<u32, Rc<Font>>,
    lines: Vec<Line>,
    count: usize,
    /// How much wider than high the page is.
    shape: f32,
}

impl Letters<'_> {
    fn follow(&mut self, content: &[u8], resources: &Dict, mut state: State, depth: u32) {
        let mut reader = Reader::new(content, 0);
        let mut held: Vec<Object> = Vec::new();
        let mut kept = Vec::new();
        // Where the next letter is, and where its row begins.
        let (mut text, mut row) = (SAME, SAME);
        while let Some(value) = reader.next() {
            let Object::Word(word) = value else {
                held.push(value);
                // Rubbish must not fill the memory.
                if held.len() > 4096 {
                    held.clear();
                }
                continue;
            };
            let number = |at: usize| held.get(at).and_then(Object::number).unwrap_or(0.);
            let numbers = || <[f64; 6]>::try_from(held.iter().filter_map(Object::number).collect::<Vec<_>>()).ok();
            let mut go_down = |by_x: f64, by_y: f64| {
                row = joined(&[1., 0., 0., 1., by_x, by_y], &row);
                row
            };
            match word.as_slice() {
                b"q" if kept.len() < 1000 => kept.push(state.clone()),
                b"Q" => state = kept.pop().unwrap_or(state),
                b"cm" => {
                    if let Some(matrix) = numbers() {
                        state.page = joined(&matrix, &state.page);
                    }
                }
                b"BT" => (text, row) = (SAME, SAME),
                b"Tf" => {
                    state.font = held.first().and_then(Object::name).and_then(|name| self.font(name, resources));
                    state.size = number(1);
                }
                b"Tc" => state.between_letters = number(0),
                b"Tw" => state.between_words = number(0),
                b"Tz" => state.stretch = number(0) / 100.,
                b"TL" => state.row = number(0),
                b"Ts" => state.raised = number(0),
                b"Td" => text = go_down(number(0), number(1)),
                b"TD" => {
                    state.row = -number(1);
                    text = go_down(number(0), number(1));
                }
                b"T*" => text = go_down(0., -state.row),
                b"Tm" => {
                    if let Some(matrix) = numbers() {
                        (text, row) = (matrix, matrix);
                    }
                }
                b"Tj" => self.write(&held, &state, &mut text),
                b"TJ" => self.write(held.first().map(Object::list).unwrap_or_default(), &state, &mut text),
                b"'" => {
                    text = go_down(0., -state.row);
                    self.write(&held, &state, &mut text);
                }
                b"\"" => {
                    (state.between_words, state.between_letters) = (number(0), number(1));
                    text = go_down(0., -state.row);
                    self.write(held.get(2..).unwrap_or_default(), &state, &mut text);
                }
                b"Do" => {
                    if let Some(name) = held.first().and_then(Object::name) {
                        self.drawing(name, resources, &state, depth);
                    }
                }
                // The bytes of a small picture follow. They could look like anything.
                b"ID" => {
                    let rest = &content[reader.at.min(content.len())..];
                    let end = memchr::memmem::find_iter(rest, b"EI").find(|at| {
                        let is_space = |at: Option<&u8>| at.is_none_or(u8::is_ascii_whitespace);
                        *at > 0 && is_space(rest.get(at - 1)) && is_space(rest.get(at + 2))
                    });
                    reader.at += end.map_or(rest.len(), |end| end + 2);
                }
                _ => {}
            }
            held.clear();
            if self.count > MOST {
                return;
            }
        }
    }

    fn font(&mut self, name: &str, resources: &Dict) -> Option<Rc<Font>> {
        let fonts = self.store.dict(resources, "Font");
        let value = fonts.get(name)?;
        let number = if let Object::Reference(number) = value { Some(*number) } else { None };
        if let Some(font) = number.and_then(|number| self.fonts.get(&number)) {
            return Some(font.clone());
        }
        let font = Rc::new(Font::new(self.store.resolve(value).dict()?, self.store));
        if let Some(number) = number {
            self.fonts.insert(number, font.clone());
        }
        Some(font)
    }

    /// A drawing that is used like a stamp can have letters too.
    fn drawing(&mut self, name: &str, resources: &Dict, state: &State, depth: u32) {
        let drawings = self.store.dict(resources, "XObject");
        let Some(value) = drawings.get(name).filter(|_| depth < DEEPEST) else { return };
        let facts = self.store.resolve(value);
        let Some(facts) = facts.dict() else { return };
        if self.store.get(facts, "Subtype").name() != Some("Form") {
            return;
        }
        let Some(content) = self.store.stream(value) else { return };
        let mut state = state.clone();
        let matrix = self.store.get(facts, "Matrix");
        let matrix: Vec<_> = matrix.list().iter().filter_map(Object::number).collect();
        if let Ok(matrix) = <Matrix>::try_from(matrix) {
            state.page = joined(&matrix, &state.page);
        }
        let own = self.store.dict(facts, "Resources");
        self.follow(&content, if own.is_empty() { resources } else { &own }, state, depth + 1);
    }

    /// Notes letters. Numbers between them move the next one.
    fn write(&mut self, parts: &[Object], state: &State, text: &mut Matrix) {
        let Some(font) = state.font.clone() else { return };
        for part in parts {
            let codes = match part {
                Object::Number(back) => {
                    let by = -back / 1000. * state.size * state.stretch;
                    *text = joined(&[1., 0., 0., 1., by, 0.], text);
                    continue;
                }
                Object::Text(codes) => codes,
                _ => continue,
            };
            for letter in font.read(codes) {
                let to_page = joined(text, &state.page);
                let wide = f64::from(letter.width) * state.size * state.stretch;
                let corners = [(0., -0.22), (wide, -0.22), (0., 0.78), (wide, 0.78)]
                    .map(|(x, y)| apply(&to_page, x, y * state.size + state.raised));
                self.note(&letter.text, corners);
                let word = if letter.is_space { state.between_words } else { 0. };
                let by = wide + (state.between_letters + word) * state.stretch;
                *text = joined(&[1., 0., 0., 1., by, 0.], text);
            }
        }
    }

    /// Adds a letter to the line before it, or begins a new one.
    fn note(&mut self, letter: &str, corners: [(f64, f64); 4]) {
        let side = |least: bool, pick: fn(&(f64, f64)) -> f64| {
            let sides = corners.iter().map(pick);
            (if least { sides.fold(f64::MAX, f64::min) } else { sides.fold(f64::MIN, f64::max) }) as f32
        };
        let (left, right) = (side(true, |it| it.0), side(false, |it| it.0));
        let (top, bottom) = (side(true, |it| it.1), side(false, |it| it.1));
        let is_seen = right >= 0. && left <= 1. && bottom >= 0. && top <= 1. && bottom > top;
        if letter.is_empty() || !is_seen {
            return;
        }
        let height = bottom - top;
        let end = self.lines.last().and_then(|line| line.edges.last()).copied().unwrap_or(0.);
        // Measured like the height, so that both can be compared.
        let gap = (left - end) * self.shape;
        let goes_on = self.lines.last().is_some_and(|line| {
            let same_row = (line.bottom - bottom).abs() < 0.4 * height && (line.top - top).abs() < 0.6 * height;
            same_row && gap > -0.5 * height && gap < 2. * height
        });
        if !goes_on {
            self.lines.push(Line { text: String::new(), edges: vec![left], top, bottom });
        }
        let Some(line) = self.lines.last_mut() else { return };
        if goes_on && gap > 0.17 * height && !line.text.ends_with(' ') && letter != " " {
            line.text.push(' ');
            line.edges.push(left);
        }
        (line.top, line.bottom) = (line.top.min(top), line.bottom.max(bottom));
        let count = letter.chars().count();
        line.text.push_str(letter);
        line.edges.extend((1..=count).map(|at| left + (right - left) * at as f32 / count as f32));
        self.count += count;
    }
}

#[cfg(test)]
#[path = "../../tests/unit/pdf/letters.rs"]
mod tests;
