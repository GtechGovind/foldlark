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
fn a_filter_puts_hidden_items_aside_until_they_are_back() {
    let mut selection = Selection::default();
    selection.all(&ROWS);
    selection.focus(&ROWS, 0);
    let visible = [3, 2];
    selection.keep_visible(&visible);
    assert_eq!((selection.count(), selection.focused_row(&visible)), (2, None));
    // Another filter, and then none: what was selected before is selected again.
    selection.keep_visible(&[0]);
    assert_eq!(rows_selected(&selection, &[0]), [0]);
    selection.toggle(&[0], 0);
    selection.keep_visible(&ROWS);
    assert_eq!(rows_selected(&selection, &ROWS), [0, 1, 2, 3, 4]);

    // Someone who selects anew means only that.
    selection.keep_visible(&visible);
    selection.all(&visible);
    selection.keep_visible(&ROWS);
    assert_eq!(rows_selected(&selection, &ROWS), [2, 3]);
}
