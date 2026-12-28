//! Groups by date: titles, keys, clicks and the box, in the list and among icons.

use backend_core::{
    actions::ActionId,
    items::{Age, Common, Group},
};
use backend_engine::files::FolderEvent;
use gpui::{Modifiers, TestAppContext};

use super::*;
use crate::files::{
    lines::Line,
    tests::{Test, named},
};

/// Two items of today, one of yesterday and three from last week.
fn grouped() -> Rows {
    let groups = [(Age::Today, 2), (Age::Yesterday, 1), (Age::LastWeek, 3)];
    let groups =
        groups.into_iter().map(|(age, items)| Group { common: Common::Age(age), items, is_folded: false }).collect();
    Rows { groups, ..named(&["a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt"]) }
}

#[gpui::test]
fn every_group_has_a_title_and_all_items(cx: &mut TestAppContext) {
    let test = Test::with(grouped(), cx);
    test.view.read_with(test.cx, |view, _| {
        let lines: Vec<Line> = (0..view.line_count()).filter_map(|at| view.line(at)).collect();
        let row = |row: usize| Line::Items { rows: row..row + 1, above: 0 };
        let title = Line::Title;
        assert_eq!(lines, [title(0), row(0), row(1), title(1), row(2), title(2), row(3), row(4), row(5)]);
        assert_eq!(view.line(9), None);
        assert!((0..6).all(|row| view.rows_from(view.line_of(row)).contains(&row)));
    });
}

#[gpui::test]
fn keys_and_clicks_pass_over_the_titles(cx: &mut TestAppContext) {
    let mut test = Test::with(grouped(), cx);
    test.cx.simulate_keystrokes("home");
    for name in ["b.txt", "c.txt", "d.txt"] {
        test.cx.simulate_keystrokes("down");
        assert_eq!(test.selected(), [name]);
    }
    test.cx.simulate_keystrokes("up");
    assert_eq!(test.selected(), ["c.txt"]);
    test.cx.simulate_keystrokes("end");
    assert_eq!(test.selected(), ["f.txt"]);
    test.cx.simulate_keystrokes("pageup");
    assert_eq!(test.selected(), ["a.txt"]);
    // The third line on screen is the second item, because the first is a title.
    test.click(2, Modifiers::none());
    assert_eq!(test.selected(), ["b.txt"]);
    test.click(3, Modifiers::none());
    assert_eq!(test.selected(), [""; 0], "a title is empty space");
}

#[gpui::test]
fn icons_start_a_new_line_for_each_group(cx: &mut TestAppContext) {
    let mut test = Test::with(grouped(), cx);
    test.act(ActionId::ViewIcons);
    test.view.read_with(test.cx, |view, _| {
        let high = view.lines_in_row();
        assert_eq!((high, view.line_count()), (4, 3 * (1 + high)));
        for (group, rows) in [0..2, 2..3, 3..6].into_iter().enumerate() {
            let first = group * (1 + high);
            assert_eq!(view.line(first), Some(Line::Title(group)));
            for above in 0..high {
                assert_eq!(view.line(first + 1 + above), Some(Line::Items { rows: rows.clone(), above }));
            }
        }
        assert_eq!(view.row_beside(5, -1), 2, "the line above is shorter");
        assert_eq!(view.row_beside(0, -1), 0);
        assert_eq!(view.row_beside(4, 1), 4, "nothing is below");
    });
}

#[gpui::test]
fn a_deleted_item_leaves_the_keyboard_on_its_neighbour(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt", "c.txt"]), cx);
    test.click(1, Modifiers::none());
    let places = Some(vec![Some(0), None, Some(1)]);
    test.send(FolderEvent::Rows(Rows { places, ..named(&["a.txt", "c.txt"]) }));
    assert_eq!(test.selected(), [""; 0], "pressing Delete again must do nothing");
    let focused = test.view.read_with(test.cx, |view, _| view.selection.focused_row(&view.rows.visible));
    assert_eq!(focused, Some(1));
}
