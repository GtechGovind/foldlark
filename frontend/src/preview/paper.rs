//! Where the pages of a document lie, below each other.

use std::sync::Arc;

/// Between two pages, and above the first one.
pub const GAP: f64 = 14.;
/// A page that is much narrower than the others is still this part of them.
const NARROWEST: f32 = 0.05;
/// A page is never longer than this many times its width.
const LONGEST: f32 = 50.;

/// Lengths are parts of the width that the widest page has on the screen. In `f64`, because a long document has
/// more points below each other than `f32` can count.
pub struct Paper {
    /// The width and height of each page.
    sizes: Vec<(f32, f32)>,
    /// Where each page begins without the gaps, and where the last one ends.
    tops: Vec<f64>,
}

impl Paper {
    pub fn new(sizes: &Arc<[(f32, f32)]>) -> Self {
        let widest = sizes.iter().map(|(width, _)| *width).fold(1., f32::max);
        let mut top = 0.;
        let mut tops = vec![0.];
        let sizes = sizes.iter().map(|(width, height)| {
            let part = (width / widest).max(NARROWEST);
            let height = part * (height / width.max(1.)).clamp(1. / LONGEST, LONGEST);
            top += f64::from(height);
            tops.push(top);
            (part, height)
        });
        Self { sizes: sizes.collect(), tops }
    }

    pub fn count(&self) -> usize {
        self.sizes.len()
    }

    /// Where the page begins when the widest one is `width` wide.
    pub fn top(&self, page: usize, width: f64) -> f64 {
        self.tops[page.min(self.count())] * width + GAP * (page as f64 + 1.)
    }

    /// Height of everything.
    pub fn height(&self, width: f64) -> f64 {
        self.top(self.count(), width)
    }

    pub fn size(&self, page: usize, width: f64) -> (f64, f64) {
        let (part, height) = self.sizes.get(page).copied().unwrap_or((1., 1.));
        (f64::from(part) * width, f64::from(height) * width)
    }

    /// The page at `y`, or the one before the gap there.
    pub fn at(&self, y: f64, width: f64) -> usize {
        let (mut from, mut to) = (0, self.count());
        while from + 1 < to {
            let middle = usize::midpoint(from, to);
            if self.top(middle, width) <= y { from = middle } else { to = middle }
        }
        from
    }

    /// The same place after the width has changed.
    pub fn moved(&self, y: f64, width: f64, new_width: f64) -> f64 {
        let page = self.at(y, width);
        let (top, height) = (self.top(page, width), self.size(page, width).1);
        let inside = ((y - top) / height).clamp(0., 1.);
        // The gaps do not grow.
        let gap = y - top - height * inside;
        self.top(page, new_width) + self.size(page, new_width).1 * inside + gap
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/paper.rs"]
mod tests;
