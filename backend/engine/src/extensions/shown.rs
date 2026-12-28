//! Checks what an add-on shows, before any of it gets to the screen.

use backend_core::preview::Table;
use backend_system::media::Pixels;
use plugin_api::extensions::{Shown, WIDEST, from_base64};

use crate::media::Picture;

/// Letters of a text and of a cell of a table.
pub(super) const LONGEST_TOLD: usize = 2_000;
const MOST_ROWS: usize = 50_000;
const MOST_CELLS: usize = 500;

pub(super) enum Checked {
    Text(String),
    Table(Table),
    Picture(Picture),
}

pub(super) fn checked(shown: Shown) -> Option<Checked> {
    Some(match shown {
        Shown::Text(text) => Checked::Text(text),
        Shown::Table(mut rows) => {
            let is_cut = rows.len() > MOST_ROWS || rows.iter().any(|row| row.len() > MOST_CELLS);
            rows.truncate(MOST_ROWS);
            for row in &mut rows {
                row.truncate(MOST_CELLS);
                row.iter_mut().for_each(|cell| *cell = clean(cell, LONGEST_TOLD, true));
            }
            let columns = rows.iter().map(Vec::len).max().filter(|columns| *columns > 0)?;
            Checked::Table(Table { rows, columns, is_cut })
        }
        Shown::Picture { width, height, base64 } => {
            let is_fine = (1..=WIDEST).contains(&width) && (1..=WIDEST).contains(&height);
            let rgba = is_fine.then(|| from_base64(&base64)).flatten()?;
            let is_whole = rgba.len() == width as usize * height as usize * 4;
            Checked::Picture(is_whole.then(|| Pixels { width, height, rgba }.into())?)
        }
    })
}

/// Takes away signs that nobody sees or that turn the text around, and cuts what is too long.
pub(super) fn clean(text: &str, longest: usize, has_lines: bool) -> String {
    let is_good = |letter: &char| {
        (!letter.is_control() || has_lines && *letter == '\n')
            && !matches!(letter, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}')
    };
    let cleaned: String = text.chars().filter(is_good).take(longest).collect();
    cleaned.trim().into()
}

#[cfg(test)]
#[path = "../../tests/unit/extensions/shown.rs"]
mod tests;
