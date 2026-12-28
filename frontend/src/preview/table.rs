//! A table that was written as text. The first row names the columns.

use backend_engine::media::Table;
use gpui::{App, Context, Entity, Focusable, IntoElement, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    table::{Column, DataTable, TableDelegate, TableState},
    tooltip::Tooltip,
};

use super::panel::SIDE;
use crate::ui::{
    text::{number, t, t_with},
    theme::colors,
};

/// Rows that decide how wide a column is.
const SAMPLE: usize = 200;
const LETTER: f32 = 7.6;
const PADDING: f32 = 26.;
const NARROWEST: f32 = 64.;
const WIDEST: f32 = 340.;

/// The rows, for the table of the component library. Its first column only counts.
struct Rows {
    table: Table,
    widths: Vec<f32>,
}

impl Rows {
    fn new(table: Table) -> Self {
        let mut longest = vec![0; table.columns];
        for row in table.rows.iter().take(SAMPLE) {
            for (longest, cell) in longest.iter_mut().zip(row) {
                *longest = cell.lines().next().map_or(0, |line| line.chars().count()).max(*longest);
            }
        }
        let width = |letters| (letters as f32 * LETTER + PADDING).clamp(NARROWEST, WIDEST);
        Self { widths: longest.into_iter().map(width).collect(), table }
    }

    /// The text at a place on the screen, where the names of the columns are no row.
    fn cell(&self, row: usize, column: usize) -> SharedString {
        match column.checked_sub(1) {
            None => number(row + 1).into(),
            Some(column) => {
                self.table.rows.get(row + 1).and_then(|row| row.get(column)).cloned().unwrap_or_default().into()
            }
        }
    }
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.table.columns + 1
    }

    fn rows_count(&self, _: &App) -> usize {
        self.table.rows.len().saturating_sub(1)
    }

    fn column(&self, at: usize, _: &App) -> Column {
        let key = SharedString::from(at.to_string());
        let Some(own) = at.checked_sub(1) else {
            let digits = self.table.rows.len().to_string().len();
            return Column::new(key, "").width(px(digits as f32 * 9. + PADDING)).resizable(false).fixed_left();
        };
        let name = self.table.rows.first().and_then(|row| row.get(own)).cloned().unwrap_or_default();
        Column::new(key, name).width(px(self.widths.get(own).copied().unwrap_or(NARROWEST)))
    }

    fn render_td(
        &mut self,
        row: usize,
        column: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let text = self.cell(row, column);
        let room = column.checked_sub(1).and_then(|column| self.widths.get(column)).copied().unwrap_or(WIDEST);
        let is_long = text.contains('\n') || text.chars().count() as f32 * LETTER + PADDING > room;
        div()
            .id(("preview-cell", column))
            .size_full()
            .truncate()
            .when(column == 0, |cell| cell.text_color(colors(cx).muted))
            .child(SharedString::from(text.replace(['\r', '\n'], " ")))
            .when(is_long, |cell| {
                cell.tooltip(move |window, cx| {
                    let text = text.clone();
                    let words = move |_: &mut Window, _: &mut App| div().max_w(px(480.)).child(text.clone());
                    Tooltip::element(words).build(window, cx)
                })
            })
    }

    fn cell_label(&self, row: usize, column: usize, _: &App) -> Option<SharedString> {
        Some(self.cell(row, column))
    }

    fn render_empty(&mut self, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(colors(cx).muted)
            .child(t("preview.no_rows"))
    }
}

pub struct TableView {
    state: Entity<TableState<Rows>>,
}

impl TableView {
    pub fn new(table: Table, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| {
            TableState::new(Rows::new(table), window, cx)
                .cell_selectable(true)
                // The first column has our own numbers.
                .row_header(false)
                .row_selectable(false)
                .col_selectable(false)
                .col_movable(false)
                .sortable(false)
        });
        Self { state }
    }

    /// Such as "1,200 rows, 8 columns".
    pub fn facts(&self, cx: &App) -> Vec<String> {
        let table = &self.state.read(cx).delegate().table;
        let count = |count, one, many| if count == 1 { t(one).into() } else { t_with(many, number(count)) };
        let mut facts = vec![
            count(table.rows.len().saturating_sub(1), "preview.one_row", "preview.rows"),
            count(table.columns, "preview.one_column", "preview.columns"),
        ];
        if table.is_cut {
            facts.push(t("preview.only_beginning").into());
        }
        facts
    }

    /// All rows, with tabs between the cells, as other programs with tables want it.
    pub fn all(&self, cx: &App) -> String {
        let clean = |cell: &String| cell.replace(['\t', '\r', '\n'], " ");
        let rows = self.state.read(cx).delegate().table.rows.iter();
        rows.map(|row| row.iter().map(clean).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
    }

    /// The text of the selected cell.
    pub fn current(&self, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let (row, column) = state.selected_cell()?;
        Some(state.delegate().cell(row, column).to_string())
    }

    /// Goes to the cell beside the selected one, or to the first. Returns whether the key did something here.
    pub fn key(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.state.update(cx, |state, cx| {
            let rows = state.delegate().rows_count(cx);
            if rows == 0 {
                return false;
            }
            let step: isize = match key {
                "up" => -1,
                "down" => 1,
                "pageup" => -(state.visible_range().rows().len().max(1) as isize),
                "pagedown" => state.visible_range().rows().len().max(1) as isize,
                "home" => isize::MIN,
                "end" => isize::MAX,
                "left" | "right" => 0,
                _ => return false,
            };
            let (row, column) = match state.selected_cell() {
                None => (0, 1),
                Some((row, column)) => {
                    let column = match key {
                        "left" => column.saturating_sub(1).max(1),
                        "right" => (column + 1).min(state.delegate().table.columns),
                        _ => column,
                    };
                    (row.saturating_add_signed(step).min(rows - 1), column)
                }
            };
            // From here on the table hears the keys itself, also left and right.
            window.focus(&state.focus_handle(cx), cx);
            state.set_selected_cell(row, column, cx);
            true
        })
    }
}

impl Render for TableView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "preview-table".into())
            .size_full()
            .px(px(SIDE))
            .child(DataTable::new(&self.state).bordered(false).accessibility_label(t("preview.table")))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/table.rs"]
mod tests;
