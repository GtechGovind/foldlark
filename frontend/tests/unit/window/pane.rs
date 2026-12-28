use gpui::{TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::{
    app::Command,
    window::tests::{Folder, go, place, run, spoken, start},
};

/// Four panes in one tab, each with a folder of its own: one, two, three and four.
fn four(cx: &mut TestAppContext) -> (Folder, Entity<MainWindow>, &mut VisualTestContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_resize(size(px(1440.), px(900.)));
    for (keys, name) in [("ctrl-shift-d f6", "two"), ("ctrl-shift-p f6", "three"), ("ctrl-shift-d f6", "four")] {
        cx.simulate_keystrokes(keys);
        go(&view, &folder.make(name), cx);
    }
    (folder, view, cx)
}

fn shown(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Vec<(Side, String)> {
    view.read_with(cx, |view, _| {
        let tab = view.tabs.active().unwrap();
        let shown = tab.panes.sides().map(|side| {
            // The view shows what the history says.
            let pane = &view.panes[&(tab.id(), side)];
            assert_eq!(pane.place, tab.panes.side(side).unwrap().current().place);
            (side, crate::window::words::place_name(&pane.place, &[]))
        });
        shown.collect()
    })
}

#[gpui::test]
fn four_panes_open_and_close_with_the_keyboard(cx: &mut TestAppContext) {
    let (_folder, view, cx) = four(cx);
    let named = |all: &[(Side, &str)]| all.iter().map(|(side, name)| (*side, name.to_string())).collect::<Vec<_>>();
    let (left, lower_left) = ((Side::Left, "one"), (Side::LowerLeft, "two"));
    assert_eq!(shown(&view, cx), named(&[left, lower_left, (Side::Right, "three"), (Side::LowerRight, "four")]));
    let names: Vec<_> = spoken(cx).into_iter().filter_map(|node| Some(node["label"].as_str()?.to_owned())).collect();
    // Files go to the pane that was active before, and only that one says so.
    for (name, count) in [("Lower right side, active", 1), ("Lower left side", 1), ("Target for copy and move", 1)] {
        assert_eq!(names.iter().filter(|own| *own == name).count(), count, "{name}");
    }
    let mut at = |name| cx.debug_bounds(name).unwrap();
    let (one, two, three, four) = (at("pane-Left"), at("pane-LowerLeft"), at("pane-Right"), at("pane-LowerRight"));
    assert!(one.bottom() < two.top() && one.right() < three.left() && three.bottom() < four.top());
    assert!((one.size.height - four.size.height).abs() < px(1.) && one.size.height > px(200.));

    // Swapped with the one above it, and back.
    cx.simulate_keystrokes("ctrl-u");
    assert_eq!(shown(&view, cx), named(&[left, lower_left, (Side::Right, "four"), (Side::LowerRight, "three")]));
    // Only the active one of the two stays.
    cx.simulate_keystrokes("ctrl-shift-d");
    assert_eq!(shown(&view, cx), named(&[left, lower_left, (Side::Right, "four")]));
    cx.simulate_keystrokes("ctrl-shift-p");
    assert_eq!(shown(&view, cx), named(&[(Side::Left, "four")]));
    assert!(matches!(place(&view, cx), Place::Folder(folder) if folder.ends_with("four")));
}

#[gpui::test]
fn the_other_panes_move_up_when_one_closes(cx: &mut TestAppContext) {
    let (_folder, view, cx) = four(cx);
    spoken(cx);
    let close = cx.debug_bounds("close-Left").unwrap().center();
    cx.simulate_click(close, gpui::Modifiers::none());
    let shown = shown(&view, cx);
    let sides: Vec<_> = shown.iter().map(|(side, name)| (*side, name.as_str())).collect();
    assert_eq!(sides, [(Side::Left, "two"), (Side::Right, "three"), (Side::LowerRight, "four")]);
    run(&view, Command::Action(ActionId::DuplicateTab), cx);
    assert_eq!(self::shown(&view, cx), shown);
}
