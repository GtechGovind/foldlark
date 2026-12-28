//! How much room names and columns need: long names lose their middle, and a column can fit its longest text.

use std::{cell::RefCell, time::SystemTime};

use backend_core::{
    items::{Item, SortBy},
    settings::ColumnId,
};
use gpui::{
    App, AppContext, Context, FontWeight, IndentAdjustment, LineFragment, LineWrapperHandle, Pixels, SharedString,
    TruncateFrom, font, px,
};

use crate::files::{
    FolderView,
    draw::columns::column_label,
    facts::total,
    words::{size_of, type_of},
};
use crate::ui::theme::FONT;

const ELLIPSIS: &str = "…";
/// A name in the icon view has no more lines than this.
pub const MOST_LINES: usize = 3;
/// So many of the longest texts are measured. Letters are not equally wide, so the one with the most may not be
/// the widest.
const LONGEST: usize = 24;
/// The arrow beside the name of the sorted column.
const ARROW: f32 = 20.;

/// Measures names in the font they are drawn with.
pub struct Measure(RefCell<LineWrapperHandle>);

impl Measure {
    pub fn new(size: f32, cx: &App) -> Self {
        // As wide as the letters of a selected name, so nothing changes when it is selected.
        let font = gpui::Font { weight: FontWeight(620.), ..font(FONT) };
        Self(RefCell::new(cx.text_system().line_wrapper(font, px(size))))
    }

    /// Whether the name loses its middle on one line this wide.
    pub fn is_cut(&self, name: &str, width: f32) -> bool {
        self.0.borrow_mut().truncation_range(name, px(width), ELLIPSIS, TruncateFrom::Middle).is_some()
    }

    /// The lines that a name takes when it may go on below.
    pub fn lines(&self, name: &str, width: f32) -> usize {
        let fragments = [LineFragment::text(name)];
        1 + self.0.borrow_mut().wrap_line(&fragments, px(width), IndentAdjustment::NoIndent).count()
    }

    /// The name without its middle, when it has no room on this many lines. Its start and its ending stay.
    pub fn without_middle(&self, name: &str, width: f32, lines: usize) -> Option<String> {
        if self.lines(name, width) <= lines {
            return None;
        }
        // Lines end where words end, so they hold less than their width.
        let mut room = width * lines as f32;
        loop {
            let cut = self.0.borrow_mut().truncation_range(name, px(room), ELLIPSIS, TruncateFrom::Middle);
            if let Some(cut) = cut {
                let short = format!("{}{ELLIPSIS}{}", &name[..cut.start], &name[cut.end..]);
                if self.lines(&short, width) <= lines || room < width {
                    return Some(short);
                }
            }
            room *= 0.94;
        }
    }

    fn width(&self, text: &str) -> f32 {
        let mut wrapper = self.0.borrow_mut();
        // Halves are enough, and the first width that does not cut the text is the one it needs.
        let (mut least, mut most) = (0., text.len() as f32 * 40.);
        while most - least > 0.5 {
            let middle = (least + most) / 2.;
            let is_cut = wrapper.truncation_range(text, px(middle), ELLIPSIS, TruncateFrom::Middle).is_some();
            *(if is_cut { &mut least } else { &mut most }) = middle;
        }
        most
    }
}

/// The longest different texts, by their letters.
pub fn longest(texts: impl Iterator<Item = String>) -> Vec<String> {
    let mut longest: Vec<(usize, String)> = Vec::new();
    for text in texts {
        let length = text.chars().count();
        let is_full = longest.len() == LONGEST;
        if is_full && longest.last().is_some_and(|(least, _)| *least >= length) {
            continue;
        }
        let at = longest.partition_point(|(other, _)| *other >= length);
        if longest.iter().any(|(_, other)| *other == text) {
            continue;
        }
        longest.insert(at, (length, text));
        longest.truncate(LONGEST);
    }
    longest.into_iter().map(|(_, text)| text).collect()
}

impl FolderView {
    /// Icons leave room for as many lines as the longest name here needs.
    pub(in crate::files) fn measure_names(&mut self, cx: &App) {
        self.name_lines = match self.icons() {
            Some(_) => self.lines_of_names(cx),
            None => 1,
        };
    }

    fn lines_of_names(&self, cx: &App) -> usize {
        let items = &self.rows.items;
        // Only the lengths are compared, which is quick for any number of names.
        let mut longest: Vec<usize> = Vec::with_capacity(LONGEST + 1);
        for &item in &self.rows.visible {
            let length = items[item].name.len();
            if longest.len() == LONGEST && longest.last().is_some_and(|&last| items[last].name.len() >= length) {
                continue;
            }
            let at = longest.partition_point(|&other| items[other].name.len() >= length);
            longest.insert(at, item);
            longest.truncate(LONGEST);
        }
        let (measure, width) = (Measure::new(self.tile_text(), cx), self.tile_name_width());
        let lines = longest.into_iter().map(|item| measure.lines(&self.shown_name(item), width));
        lines.max().unwrap_or(1).min(MOST_LINES)
    }

    /// Makes the column as wide as its longest text. The edge beside the names gives them all the room there is,
    /// so it does this for every column.
    pub(in crate::files) fn fit_column(&mut self, id: &ColumnId, cx: &mut Context<Self>) {
        let is_first = self.columns_shown().next().is_some_and(|(first, _)| first == id);
        if is_first { self.fit_all_columns(cx) } else { self.fit(vec![id.clone()], cx) }
    }

    pub(in crate::files) fn fit_all_columns(&mut self, cx: &mut Context<Self>) {
        self.fit(self.columns_shown().map(|(id, _)| id.clone()).collect(), cx);
    }

    fn fit(&mut self, columns: Vec<ColumnId>, cx: &mut Context<Self>) {
        let (rows, dates, now) = (self.rows.clone(), self.dates(), SystemTime::now());
        // What the engine or Windows found out so far. The other columns say something about every item.
        let known: Vec<_> = columns.iter().map(|id| self.known_texts(id)).collect();
        let texts = cx.background_spawn(async move {
            let text = |by, at: usize, item: &Item| match by {
                SortBy::Date => dates.text(item, now),
                SortBy::Size => size_of(item, total(&rows, at)),
                _ => type_of(item),
            };
            let of = |(id, known): (ColumnId, Vec<String>)| match id.sorts() {
                Some(by) => (id, longest(rows.items.iter().enumerate().map(|(at, item)| text(by, at, item)))),
                None => (id, longest(known.into_iter())),
            };
            columns.into_iter().zip(known).map(of).collect::<Vec<_>>()
        });
        self.fitter = cx.spawn(async move |this, cx| {
            let texts = texts.await;
            // The pane may be closing.
            let _ = this.update(cx, |this, cx| {
                let measure = Measure::new(this.text, cx);
                for (id, texts) in texts {
                    let sign = this.sign_width(&id);
                    let widths = texts.iter().map(|text| measure.width(text) + sign);
                    let width = widths.fold(measure.width(&column_label(&id, cx)) + ARROW, f32::max);
                    this.set_column(&id, width.ceil() + 2., cx);
                }
            });
        });
    }
}

impl FolderView {
    fn known_texts(&self, id: &ColumnId) -> Vec<String> {
        let all = || self.rows.visible.iter().copied();
        match id {
            ColumnId::Checksum => self.known_sums().take(LONGEST).collect(),
            ColumnId::Git => all().filter_map(|at| self.git_words(at)).map(str::to_owned).collect(),
            ColumnId::Property(name) => all().filter_map(|at| self.property(at, name)).map(String::from).collect(),
            ColumnId::Type | ColumnId::Date | ColumnId::Size => Vec::new(),
        }
    }
}

/// The name as it is drawn, and whether something of it is missing.
pub fn fitted(measure: &Measure, name: SharedString, width: Pixels, lines: usize) -> (SharedString, bool) {
    let width = f32::from(width);
    if lines == 1 {
        // One line is cut where it is drawn.
        let is_cut = measure.is_cut(&name, width);
        return (name, is_cut);
    }
    match measure.without_middle(&name, width, lines) {
        Some(short) => (short.into(), true),
        None => (name, false),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/fit.rs"]
mod tests;
