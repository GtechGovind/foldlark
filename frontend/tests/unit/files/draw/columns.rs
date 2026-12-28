use backend_core::organise::{ListId, Listed};
use gpui::{Modifiers, TestAppContext};

use super::*;
use crate::files::tests::{Test, many};

fn shown(test: &mut Test) -> Vec<ColumnId> {
    test.view.read_with(test.cx, |view, _| view.columns_shown().map(|(id, _)| id.clone()).collect())
}

/// The middle of a column name.
fn middle(test: &mut Test, id: ColumnId) -> gpui::Point<gpui::Pixels> {
    let name: &'static str = String::leak(format!("column-{}", String::from(id)));
    test.cx.debug_bounds(name).unwrap().center()
}

#[gpui::test]
fn a_dragged_column_goes_where_it_is_dropped_and_stays_there(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    assert_eq!(shown(&mut test), [ColumnId::Type, ColumnId::Date, ColumnId::Size]);
    let (from, to) = (middle(&mut test, ColumnId::Size), middle(&mut test, ColumnId::Type));
    test.cx.simulate_mouse_down(from, gpui::MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::none());
    test.cx.run_until_parked();
    assert_eq!(shown(&mut test), [ColumnId::Size, ColumnId::Type, ColumnId::Date]);
    let order = test.view.read_with(test.cx, |view, _| view.look.order.by);
    assert_eq!(order, SortBy::Name, "a drag is no click");
}

#[gpui::test]
fn the_keyboard_moves_a_column_over_the_ones_on_screen(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    let shift = |test: &mut Test, is_right| {
        test.view.update(test.cx, |view, cx| view.shift_column(&ColumnId::Date, is_right, cx));
    };
    shift(&mut test, false);
    assert_eq!(shown(&mut test), [ColumnId::Date, ColumnId::Type, ColumnId::Size]);
    shift(&mut test, false);
    assert_eq!(shown(&mut test)[0], ColumnId::Date, "there is nothing further left");
    shift(&mut test, true);
    shift(&mut test, true);
    assert_eq!(shown(&mut test), [ColumnId::Type, ColumnId::Size, ColumnId::Date]);
}

#[gpui::test]
fn columns_can_be_hidden_and_new_ones_come_last(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    let artist = ColumnId::Property("System.Music.Artist".into());
    test.view.update(test.cx, |view, cx| {
        view.show_column(&ColumnId::Type, false, cx);
        view.show_column(&artist, true, cx);
    });
    assert_eq!(shown(&mut test), [ColumnId::Date, ColumnId::Size, artist.clone()]);
    let all = test.view.read_with(test.cx, |view, cx| view.all_columns(cx));
    let is_visible = |id: &ColumnId| all.iter().find(|column| column.id == *id).unwrap().is_visible;
    assert!(is_visible(&artist) && !is_visible(&ColumnId::Type));
}

#[gpui::test]
fn in_a_narrow_pane_the_names_keep_their_room(cx: &mut TestAppContext) {
    let test = Test::with(many(3), cx);
    test.view.update(test.cx, |view, cx| {
        let artist = ColumnId::Property("System.Music.Artist".into());
        view.show_column(&artist, true, cx);
        view.move_column(&artist, &ColumnId::Type, cx);
        for width in (0..900).step_by(10) {
            view.width = width as f32;
            let shown: Vec<_> = view.columns_shown().map(|(id, _)| id.clone()).collect();
            assert!(shown.is_empty() || view.name_width() >= NARROWEST_NAME, "{width}");
            // The chosen one goes first, and the date stays longest.
            assert!(!shown.contains(&artist) || shown.len() == 4, "{width} {shown:?}");
            assert!(shown.is_empty() || shown.contains(&ColumnId::Date), "{width} {shown:?}");
        }
    });
}

#[gpui::test]
fn a_list_always_shows_the_folders_and_leaves_date_and_size_to_the_user(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    test.view.update(test.cx, |view, cx| {
        view.place = Place::List(Listed::Saved(ListId(1)));
        view.show_column(&ColumnId::Type, false, cx);
        view.show_column(&ColumnId::Size, false, cx);
        view.show_column(&ColumnId::Checksum, true, cx);
        view.set_column(&ColumnId::Type, 90., cx);
    });
    assert_eq!(shown(&mut test), [ColumnId::Type, ColumnId::Date]);
    let (all, width) =
        test.view.read_with(test.cx, |view, cx| (view.all_columns(cx), view.column_width(&ColumnId::Type)));
    assert_eq!(all.into_iter().map(|column| column.id).collect::<Vec<_>>(), [ColumnId::Date, ColumnId::Size]);
    assert_eq!(width, Some(ORIGIN));
}
