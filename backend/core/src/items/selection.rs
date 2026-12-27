//! Which items are selected, with the rules of File Explorer.
//!
//! The selection remembers items, not rows, so sorting cannot move it to another file.
//! Methods take `visible`, the rows on screen, and a row is a place in that list. A row that
//! does not exist changes nothing.

use crate::logs::{Job, events};

/// The selected items of one folder.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// One mark for each item. Items past the end are not selected.
    marks: Vec<bool>,
    count: usize,
    /// The item that has the keyboard.
    pub(super) focused: Option<usize>,
    /// Where a Shift range starts.
    anchor: Option<usize>,
    /// The marks from before the box drag that is going on.
    before_box: Vec<bool>,
}

impl Selection {
    /// Selects one row and nothing else. For a click or an arrow key.
    pub fn click(&mut self, visible: &[usize], row: usize) {
        let Some(&item) = visible.get(row) else { return };
        let job = Job::start(events::SELECTION_CHANGE);
        self.select_only([item]);
        self.start_at(item);
        self.finish(job);
    }

    /// Adds the row, or takes it out when it is selected. For Ctrl and click.
    pub fn toggle(&mut self, visible: &[usize], row: usize) {
        let Some(&item) = visible.get(row) else { return };
        let job = Job::start(events::SELECTION_CHANGE);
        self.flip(item);
        self.start_at(item);
        self.finish(job);
    }

    /// Selects from the last clicked row to this one. For Shift and click.
    ///
    /// With `keep`, for Ctrl and Shift together, what was selected stays selected.
    pub fn range(&mut self, visible: &[usize], row: usize, keep: bool) {
        let Some(&item) = visible.get(row) else { return };
        let job = Job::start(events::SELECTION_CHANGE);
        let anchor = self.anchor.and_then(|anchor| row_of(visible, anchor)).unwrap_or(0);
        if !keep {
            self.clear_marks();
        }
        for &item in &visible[anchor.min(row)..=anchor.max(row)] {
            self.mark(item);
        }
        self.anchor = visible.get(anchor).copied();
        self.focused = Some(item);
        self.finish(job);
    }

    /// Selects every visible item. Items a filter hides are left out.
    pub fn all(&mut self, visible: &[usize]) {
        let job = Job::start(events::SELECTION_CHANGE);
        self.select_only(visible.iter().copied());
        self.finish(job);
    }

    /// Selects the visible items that were not selected, and only those.
    pub fn invert(&mut self, visible: &[usize]) {
        let job = Job::start(events::SELECTION_CHANGE);
        let others: Vec<usize> = visible.iter().copied().filter(|&item| !self.is_selected(item)).collect();
        self.select_only(others);
        self.finish(job);
    }

    /// Selects nothing. The focus stays.
    pub fn clear(&mut self) {
        let job = Job::start(events::SELECTION_CHANGE);
        self.clear_marks();
        self.finish(job);
    }

    /// Starts a box drag. With `keep`, for Ctrl, the box turns what it touches around.
    pub fn start_box(&mut self, keep: bool) {
        if !keep {
            self.clear_marks();
        }
        self.before_box.clone_from(&self.marks);
    }

    /// Shows the box as it is now. `rows` are all the rows it touches, each once.
    pub fn drag_box(&mut self, visible: &[usize], rows: impl IntoIterator<Item = usize>) {
        self.marks.clone_from(&self.before_box);
        self.count = self.marks.iter().filter(|&&mark| mark).count();
        for row in rows {
            if let Some(&item) = visible.get(row) {
                self.flip(item);
            }
        }
    }

    /// Ends the box drag and keeps what it selected.
    pub fn end_box(&mut self) {
        let job = Job::start(events::SELECTION_CHANGE);
        self.before_box = Vec::new();
        self.finish(job);
    }

    /// Moves the keyboard to a row without selecting it. For Ctrl and an arrow key.
    pub fn focus(&mut self, visible: &[usize], row: usize) {
        if let Some(&item) = visible.get(row) {
            self.focused = Some(item);
        }
    }

    /// Lets go of items that are not visible, so no action touches a file the user cannot see.
    ///
    /// Call it after every filter. Sorting needs no call.
    pub fn keep_visible(&mut self, visible: &[usize]) {
        let mut shown = vec![false; self.marks.len().max(self.before_box.len())];
        for &item in visible {
            if let Some(shown) = shown.get_mut(item) {
                *shown = true;
            }
        }
        for marks in [&mut self.marks, &mut self.before_box] {
            marks.iter_mut().zip(&shown).for_each(|(mark, shown)| *mark &= shown);
        }
        self.count = self.marks.iter().filter(|&&mark| mark).count();
        self.focused = self.focused.filter(|&item| row_of(visible, item).is_some());
        self.anchor = self.anchor.filter(|&item| row_of(visible, item).is_some());
    }

    /// Follows the items to their new positions after [`super::remove_items`].
    pub fn items_moved(&mut self, places: &[Option<usize>]) {
        let place = |item: usize| places.get(item).copied().flatten();
        for marks in [&mut self.marks, &mut self.before_box] {
            let mut old = 0..;
            marks.retain(|_| old.next().and_then(place).is_some());
        }
        self.count = self.marks.iter().filter(|&&mark| mark).count();
        self.focused = self.focused.and_then(place);
        self.anchor = self.anchor.and_then(place);
    }

    /// Whether the item at this position in the item list is selected.
    pub fn is_selected(&self, item: usize) -> bool {
        self.marks.get(item).is_some_and(|&mark| mark)
    }

    /// How many items are selected.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The selected items from top to bottom, as positions in the item list.
    pub fn selected<'a>(&'a self, visible: &'a [usize]) -> impl Iterator<Item = usize> + 'a {
        visible.iter().copied().filter(|&item| self.is_selected(item))
    }

    /// The row that has the keyboard.
    pub fn focused_row(&self, visible: &[usize]) -> Option<usize> {
        self.focused.and_then(|item| row_of(visible, item))
    }

    pub(super) fn start_at(&mut self, item: usize) {
        self.focused = Some(item);
        self.anchor = Some(item);
    }

    fn select_only(&mut self, items: impl IntoIterator<Item = usize>) {
        self.clear_marks();
        items.into_iter().for_each(|item| self.mark(item));
    }

    fn clear_marks(&mut self) {
        self.marks.clear();
        self.count = 0;
    }

    pub(super) fn mark(&mut self, item: usize) {
        if !self.is_selected(item) {
            self.flip(item);
        }
    }

    fn flip(&mut self, item: usize) {
        if item >= self.marks.len() {
            self.marks.resize(item + 1, false);
        }
        self.marks[item] = !self.marks[item];
        if self.marks[item] {
            self.count += 1;
        } else {
            self.count -= 1;
        }
    }

    fn finish(&self, job: Job) {
        job.done(Some(self.count as u64));
    }
}

fn row_of(visible: &[usize], item: usize) -> Option<usize> {
    visible.iter().position(|&other| other == item)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Six items, shown in reverse order.
    const ROWS: [usize; 6] = [5, 4, 3, 2, 1, 0];

    fn rows_selected(selection: &Selection, visible: &[usize]) -> Vec<usize> {
        let rows: Vec<usize> = (0..visible.len()).filter(|&row| selection.is_selected(visible[row])).collect();
        assert_eq!(selection.count(), rows.len());
        assert_eq!(selection.selected(visible).count(), rows.len());
        rows
    }

    #[test]
    fn click_ctrl_and_shift_behave_as_in_file_explorer() {
        let mut selection = Selection::default();
        let mut check = |change: &dyn Fn(&mut Selection), rows: &[usize]| {
            change(&mut selection);
            assert_eq!(rows_selected(&selection, &ROWS), rows);
        };
        // Shift with nothing clicked before starts at the top.
        check(&|s| s.range(&ROWS, 1, false), &[0, 1]);
        check(&|s| s.click(&ROWS, 2), &[2]);
        check(&|s| s.range(&ROWS, 4, false), &[2, 3, 4]);
        // The range turns around the row that was clicked, not the last one.
        check(&|s| s.range(&ROWS, 0, false), &[0, 1, 2]);
        check(&|s| s.toggle(&ROWS, 5), &[0, 1, 2, 5]);
        check(&|s| s.range(&ROWS, 4, true), &[0, 1, 2, 4, 5]);
        check(&|s| s.toggle(&ROWS, 1), &[0, 2, 4, 5]);
        check(&|s| s.invert(&ROWS), &[1, 3]);
        check(&|s| s.all(&ROWS), &[0, 1, 2, 3, 4, 5]);
        check(&|s| s.click(&ROWS, 99), &[0, 1, 2, 3, 4, 5]);
        check(&|s| s.clear(), &[]);
    }

    #[test]
    fn a_box_follows_the_pointer_and_ctrl_turns_rows_around() {
        let mut selection = Selection::default();
        selection.click(&ROWS, 0);
        selection.start_box(true);
        selection.drag_box(&ROWS, [0, 1, 2, 3]);
        assert_eq!(rows_selected(&selection, &ROWS), [1, 2, 3]);
        selection.drag_box(&ROWS, [1, 99]);
        assert_eq!(rows_selected(&selection, &ROWS), [0, 1]);
        selection.end_box();
        selection.start_box(false);
        // A grid gives rows that are not next to each other.
        selection.drag_box(&ROWS, [2, 5]);
        selection.end_box();
        assert_eq!(rows_selected(&selection, &ROWS), [2, 5]);
    }

    #[test]
    fn sorting_again_keeps_the_same_files() {
        let mut selection = Selection::default();
        selection.click(&ROWS, 1);
        let sorted_again = [4, 0, 1, 2, 3, 5];
        assert_eq!(rows_selected(&selection, &sorted_again), [0]);
        assert_eq!(selection.focused_row(&sorted_again), Some(0));
        selection.range(&sorted_again, 2, false);
        assert_eq!(rows_selected(&selection, &sorted_again), [0, 1, 2]);
    }

    #[test]
    fn a_filter_leaves_only_visible_items_selected() {
        let mut selection = Selection::default();
        selection.all(&ROWS);
        selection.focus(&ROWS, 0);
        let visible = [3, 2];
        selection.keep_visible(&visible);
        assert_eq!((selection.count(), selection.focused_row(&visible)), (2, None));
        // Without the filter, the items it hid are not selected again.
        assert_eq!(rows_selected(&selection, &ROWS), [2, 3]);
        selection.clear();
        selection.all(&visible);
        assert_eq!(rows_selected(&selection, &ROWS), [2, 3]);
    }
}
