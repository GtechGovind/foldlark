use gpui::{TestAppContext, point, px, size};

use super::{
    super::tests::{Test, folder_with},
    *,
};

/// Opens the menu of an empty place.
fn show(test: &mut Test) {
    test.cx.simulate_resize(size(px(900.), px(900.)));
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
}

fn choose(test: &mut Test, label: &'static str) {
    let row = test.sees(label).unwrap_or_else(|| panic!("{label} is there"));
    test.cx.simulate_click(row.center(), Default::default());
    test.cx.run_until_parked();
}

fn background(test: &mut Test) -> MenuEdit {
    test.cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.menu("background")))
}

/// Changes the menu as a user with a keyboard does: into the entry that is `down` rows below the first, and to this command.
fn press(test: &mut Test, down: usize, command: usize) {
    // The pointer may have lit another row.
    test.cx.simulate_keystrokes("home");
    if down > 0 {
        test.cx.simulate_keystrokes(&["down"].repeat(down).join(" "));
    }
    test.cx.simulate_keystrokes("right");
    if command > 0 {
        test.cx.simulate_keystrokes(&["down"].repeat(command).join(" "));
    }
    test.cx.simulate_keystrokes("enter");
    test.cx.run_until_parked();
}

#[gpui::test]
fn an_entry_is_hidden_and_comes_back(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    show(&mut test);
    choose(&mut test, EDIT);
    assert!(test.sees("menus.edit.title").is_some());
    // The first entry is "New folder".
    press(&mut test, 0, SHOW);
    assert!(background(&mut test).is_hidden("menus.new_folder"));
    // The editor stays open with the keyboard where it was, so the same key takes it back.
    test.cx.simulate_keystrokes("enter");
    test.cx.run_until_parked();
    assert!(!background(&mut test).is_hidden("menus.new_folder"));
    test.cx.simulate_keystrokes("enter");
    test.cx.run_until_parked();
    choose(&mut test, "menus.edit.done");
    assert!(test.sees("menus.new_folder").is_none() && test.sees("menus.new_file").is_some());
    test.cx.simulate_keystrokes("escape");
    show(&mut test);
    assert!(test.sees("menus.new_folder").is_none());
    choose(&mut test, EDIT);
    choose(&mut test, RESET);
    assert!(test.sees("menus.new_folder").is_some());
    assert!(test.sees(RESET).is_none());
}

#[gpui::test]
fn with_everything_hidden_one_click_brings_the_menu_back(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    show(&mut test);
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, _, cx| {
            let mut edit = layer.changes(cx);
            layer.plain.menu.all().for_each(|row| edit.show(row.id(), false));
            change_settings(|settings| settings.set_menu(edit), cx);
        });
    });
    show(&mut test);
    assert!(test.sees("menus.properties").is_none() && test.sees(EDIT).is_some());
    choose(&mut test, RESET);
    assert!(test.sees("menus.properties").is_some());
    assert_eq!(background(&mut test).hidden, Vec::<String>::new());
}

#[gpui::test]
fn an_entry_moves_and_stays_at_the_top(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    show(&mut test);
    choose(&mut test, EDIT);
    // Up is grey for the first entry, so the third command is "Move down".
    press(&mut test, 0, 2);
    assert_eq!(background(&mut test).parts[1], ["menus.new_file", "menus.new_folder"]);
    test.cx.simulate_keystrokes("escape escape");
    show(&mut test);
    assert!(test.sees("menus.new_file").unwrap().top() < test.sees("menus.new_folder").unwrap().top());
    choose(&mut test, EDIT);
    press(&mut test, 2, PIN);
    let pinned = background(&mut test).pinned;
    assert_eq!(pinned, ["menus.paste"]);
    choose(&mut test, "menus.edit.done");
    let first = test.sees("menus.paste").unwrap();
    assert!(first.top() < test.sees("menus.new_file").unwrap().top());
}

#[gpui::test]
fn an_entry_gets_another_name(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    show(&mut test);
    choose(&mut test, EDIT);
    // Without "Move up", which is grey here.
    press(&mut test, 0, 3);
    test.cx.simulate_input("Box");
    test.cx.simulate_keystrokes("enter");
    test.cx.run_until_parked();
    assert_eq!(background(&mut test).names["menus.new_folder"], "Box");
    assert!(test.sees("menus.edit.title").is_some());

    // Escape leaves the name, and an empty one gives the old one back.
    test.cx.simulate_keystrokes("enter");
    test.cx.simulate_input("Other");
    test.cx.simulate_keystrokes("escape");
    test.cx.run_until_parked();
    assert_eq!(background(&mut test).names["menus.new_folder"], "Box");
    test.cx.simulate_keystrokes("enter backspace enter");
    test.cx.run_until_parked();
    assert!(background(&mut test).names.is_empty());
}
