use super::{
    super::rows::{Choice, Row},
    *,
};

fn menu(tiles: usize, groups: &[usize]) -> Menu {
    let rows = |count| (0..count).map(|_| Row::new("copy", "menus.copy", Choice::Nothing)).collect();
    Menu { tiles: rows(tiles), ..Menu::new(groups.iter().map(|count| rows(*count)).collect()) }
}

#[test]
fn heights_and_rows_add_up() {
    assert_eq!(height(&menu(0, &[2, 1])), px(16. + 3. * 36. + 13.));
    assert_eq!(height(&menu(4, &[1])), px(16. + 66. + 36.));
    let all = menu(4, &[2, 1]);
    assert_eq!(row_top(&all, 3), (px(8.), 0));
    assert_eq!(row_top(&all, 4), (px(8. + 66.), 1));
    // The line between the groups counts as well.
    assert_eq!(row_top(&all, 6), (px(8. + 66. + 72. + 13.), 4));
}

#[test]
fn a_menu_stays_in_the_window_and_the_one_beside_goes_where_there_is_room() {
    let (menu, whole) = (menu(0, &[4]), size(px(900.), px(600.)));
    assert_eq!(main(&menu, point(px(40.), px(40.)), whole).origin, point(px(40.), px(40.)));
    let low = main(&menu, point(px(899.), px(599.)), whole);
    assert_eq!((low.right(), low.bottom()), (px(892.), px(592.)));
    let small = main(&menu, point(px(5.), px(5.)), size(px(200.), px(100.)));
    assert_eq!(small, Bounds::new(point(px(8.), px(8.)), size(px(184.), px(84.))));

    let left = main(&menu, point(px(40.), px(40.)), whole);
    assert_eq!(beside(&menu, left, px(100.), whole).origin, point(px(344.), px(92.)));
    assert_eq!(beside(&menu, low, px(500.), whole).right(), low.left() - px(4.));
}
