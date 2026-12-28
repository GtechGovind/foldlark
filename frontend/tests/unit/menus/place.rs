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
    assert_eq!(beside(&menu, 0, left, px(100.), whole), point(px(344.), px(92.)));
    assert_eq!(beside(&menu, 0, low, px(500.), whole), point(low.left() - px(304.), px(432.)));
    // Room for rows that come later.
    assert_eq!(beside(&menu, 3, low, px(500.), whole).y, px(432. - 121.));
}

#[test]
fn a_menu_that_grows_keeps_its_corner() {
    let whole = size(px(900.), px(600.));
    let (short, long) = (menu(0, &[4]), menu(0, &[4, 3]));
    let at = corner(&short, 3, point(px(899.), px(599.)), whole);
    assert_eq!(fixed(&short, at, whole).origin, fixed(&long, at, whole).origin);
    assert_eq!(fixed(&long, at, whole).bottom(), px(592.));
    // More than expected is scrolled to.
    let longer = fixed(&menu(0, &[4, 9]), at, whole);
    assert_eq!((longer.origin, longer.bottom()), (at, px(592.)));
    // Where there is room, the corner is at the pointer.
    assert_eq!(corner(&short, 3, point(px(40.), px(40.)), whole), point(px(40.), px(40.)));
    // A window that got smaller.
    let small = size(px(200.), px(100.));
    assert_eq!(fixed(&long, at, small), main(&long, at, small));
}
