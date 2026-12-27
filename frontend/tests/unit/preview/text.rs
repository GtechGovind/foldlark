//! What the other tests look at.

use super::*;

impl TextView {
    pub fn visible(&self) -> Vec<(Option<u64>, String)> {
        let count = (self.height / self.row) as usize + 2;
        self.rows.iter().skip(self.top()).take(count).map(|row| (row.number, row.text.to_string())).collect()
    }

    pub fn is_cut_right(&self) -> bool {
        self.cut_for == self.columns
    }

    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn row_height(&self) -> Pixels {
        self.row
    }

    pub fn bar(&self) -> Bar {
        self.bar.clone()
    }
}
