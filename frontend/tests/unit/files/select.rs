//! Selecting with the mouse and the keyboard.

use backend_core::actions::ActionId;
use gpui::{Modifiers, MouseButton, MouseDownEvent, TestAppContext};

use super::tests::{Test, named};
use super::*;

#[gpui::test]
fn clicks_select_as_in_file_explorer(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt", "c.txt", "d.txt"]), cx);
    test.click(1, Modifiers::default());
    assert_eq!(test.selected(), ["b.txt"]);
    test.click(3, Modifiers::control());
    assert_eq!(test.selected(), ["b.txt", "d.txt"]);
    test.click(1, Modifiers::control());
    assert_eq!(test.selected(), ["d.txt"]);
    test.click(0, Modifiers::default());
    test.click(2, Modifiers::shift());
    assert_eq!(test.selected(), ["a.txt", "b.txt", "c.txt"]);
    let facts = test.view.read_with(test.cx, |view, _| view.facts());
    assert_eq!((facts.shown, facts.selected, facts.selected_size), (4, 3, 30));
    // Below the last row there is nothing.
    test.click(9, Modifiers::default());
    assert!(test.selected().is_empty());
}

#[gpui::test]
fn the_files_around_one_are_found_for_the_preview(cx: &mut TestAppContext) {
    let names: Vec<_> = (1..=9).flat_map(|at| [format!("{at}.png"), format!("{at}.txt")]).collect();
    let mut test = Test::with(named(&names.iter().map(String::as_str).collect::<Vec<_>>()), cx);
    let mut around = |row: Option<usize>| {
        match row {
            Some(row) => test.click(row, Modifiers::default()),
            None => test.cx.simulate_keystrokes("end"),
        }
        test.view.read_with(test.cx, |view, _| {
            let found = view.around(5, |item| item.name.ends_with("png")).into_iter();
            found.map(|(_, item)| item.name.trim_end_matches(".png").to_owned()).collect::<Vec<_>>().join(" ")
        })
    };
    assert_eq!(around(Some(0)), "1 2 3 4 5");
    assert_eq!(around(Some(8)), "3 4 5 6 7");
    // Beside a file that does not fit.
    assert_eq!(around(Some(9)), "4 5 6 7 8");
    assert_eq!(around(None), "5 6 7 8 9");
}

#[gpui::test]
fn the_keyboard_moves_selects_and_jumps(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["apple.txt", "bean.txt", "beet.txt", "corn.txt"]), cx);
    test.cx.simulate_keystrokes("down down");
    assert_eq!(test.selected(), ["bean.txt"]);
    test.cx.simulate_keystrokes("shift-down");
    assert_eq!(test.selected(), ["bean.txt", "beet.txt"]);
    test.cx.simulate_keystrokes("end");
    assert_eq!(test.selected(), ["corn.txt"]);
    test.cx.simulate_keystrokes("ctrl-home ctrl-space");
    assert_eq!(test.selected(), ["apple.txt", "corn.txt"]);
    test.cx.simulate_keystrokes("b e e");
    assert_eq!(test.selected(), ["beet.txt"]);
    test.act(ActionId::SelectAll);
    test.act(ActionId::InvertSelection);
    assert!(test.selected().is_empty());
}

#[gpui::test]
fn a_box_selects_what_it_touches(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt", "c.txt"]), cx);
    let (below, middle) = (test.at_row(5), test.at_row(1));
    test.cx.simulate_mouse_down(below, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_move(middle, MouseButton::Left, Modifiers::default());
    assert_eq!(test.selected(), ["b.txt", "c.txt"]);
    let last = test.at_row(2);
    test.cx.simulate_mouse_move(last, MouseButton::Left, Modifiers::default());
    assert_eq!(test.selected(), ["c.txt"]);
    test.cx.simulate_mouse_up(last, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_move(middle, None, Modifiers::default());
    assert_eq!(test.selected(), ["c.txt"]);
}

#[gpui::test]
fn a_double_click_opens_and_a_right_click_shows_the_menu(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    let at = test.at_row(1);
    for click_count in [1, 2] {
        test.cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
    }
    test.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert!(matches!(test.asked.borrow_mut().pop(), Some(Command::Action(ActionId::Open))));
    let at = test.at_row(0);
    test.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    assert!(matches!(test.asked.borrow_mut().pop(), Some(Command::ShowMenu(place)) if place == at));
    assert_eq!(test.selected(), ["a.txt"]);
}

#[gpui::test]
fn the_middle_button_opens_only_folders_aside(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["sub", "a.txt"]), cx);
    for row in [1, 0] {
        let at = test.at_row(row);
        test.cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
        test.cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    }
    let asked = test.asked.take();
    let [Command::GoAside(Place::Folder(folder))] = asked.as_slice() else { panic!("{asked:?}") };
    assert_eq!(folder, &ItemPath::from(r"C:\made up\sub"));
    assert!(test.selected().is_empty());
}
