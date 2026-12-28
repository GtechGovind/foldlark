//! The fingers come from here, not from Windows.

use backend_core::{actions::ActionId, navigation::Place, settings::ViewAs};
use backend_engine::touch::Does;
use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{
    app::{Command, change_settings},
    window::tests::{Folder, place, run, start, until},
};

/// A window on a folder with these folders inside, and what they are.
fn window<'a>(names: &[&str], cx: &'a mut TestAppContext) -> (Folder, Entity<MainWindow>, &'a mut VisualTestContext) {
    touch::set(false);
    let (folder, view, cx) = start(cx, |folder| {
        names.iter().for_each(|name| _ = folder.make(&format!("here/{name}")));
        Place::Folder(folder.make("here"))
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    until(cx, |cx| facts(&view, cx).0 == names.len());
    (folder, view, cx)
}

/// How many items there are, and how many are selected.
fn facts(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> (usize, usize) {
    view.read_with(cx, |view, cx| {
        let facts = view.active_pane().unwrap().facts(cx);
        (facts.shown, facts.selected)
    })
}

/// The middle of a row, below the head and the column names.
fn row(at: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    let front = cx.debug_bounds("front").unwrap();
    let row = touch::target(40.);
    front.origin + point(px(160.), px(68. + touch::target(28.) + row * (at as f32 + 0.5)))
}

fn finger(view: &Entity<MainWindow>, id: u32, does: Does, at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let at = at * window.scale_factor();
        MainWindow::touched(
            view,
            Finger { id, does, at: (f32::from(at.x) as i32, f32::from(at.y) as i32) },
            window,
            cx,
        );
    });
    cx.run_until_parked();
}

fn tap(view: &Entity<MainWindow>, at: Point<Pixels>, cx: &mut VisualTestContext) {
    finger(view, 1, Does::Touch, at, cx);
    finger(view, 1, Does::Lift, at, cx);
}

fn drag(view: &Entity<MainWindow>, from: Point<Pixels>, by: Point<Pixels>, cx: &mut VisualTestContext) {
    finger(view, 1, Does::Touch, from, cx);
    for step in 1..=10 {
        finger(view, 1, Does::Move, from + by * (step as f32 / 10.), cx);
    }
    // It rests, so nothing glides on.
    std::thread::sleep(Duration::from_millis(60));
    finger(view, 1, Does::Lift, from + by, cx);
}

fn wait(time: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

#[gpui::test]
fn a_tap_selects_two_open_and_the_mode_comes_and_goes(cx: &mut TestAppContext) {
    let (folder, view, cx) = window(&["a", "b"], cx);
    let first = row(0, cx);
    tap(&view, first, cx);
    assert_eq!(facts(&view, cx), (2, 1));
    // Not before the second tap could have come, or it would hit another row.
    assert!(!touch::is_on() && cx.debug_bounds("touch-bar").is_none());
    tap(&view, first, cx);
    until(cx, |cx| place(&view, cx) == Place::Folder(folder.0.join("here/a")));
    wait(CALM, cx);
    assert!(touch::is_on() && cx.debug_bounds("touch-bar").is_some());
    // The hand rests on the mouse. Then it takes it.
    cx.simulate_mouse_move(first, None, gpui::Modifiers::default());
    cx.simulate_mouse_move(first + point(px(2.), px(2.)), None, gpui::Modifiers::default());
    assert!(touch::is_on());
    cx.simulate_mouse_move(first + point(px(20.), px(2.)), None, gpui::Modifiers::default());
    assert!(!touch::is_on() && cx.debug_bounds("touch-bar").is_none());
}

#[gpui::test]
fn everything_to_press_is_large_enough_while_fingers_are_used(cx: &mut TestAppContext) {
    let (_folder, view, cx) = window(&["a", "b"], cx);
    let small = cx.debug_bounds("tab-0").unwrap().size.height;
    assert!(small < px(touch::TARGET));
    cx.update(|_, cx| change_settings(|settings| settings.touch = Touch::On, cx));
    cx.run_until_parked();
    for name in [
        "tab-0",
        "part-0-0",
        "name",
        "touch-cut",
        "touch-trash",
        "touch-move",
        "touch-shelf",
        "touch-several",
        "touch-more",
    ] {
        let size = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}")).size;
        assert!(size.width >= px(touch::TARGET) && size.height >= px(touch::TARGET), "{name}: {size:?}");
    }
    run(&view, Command::Action(ActionId::OpenStack), cx);
    let appears = |name: &'static str, cx: &mut VisualTestContext| {
        until(cx, |cx| {
            wait(Duration::from_millis(50), cx);
            cx.debug_bounds(name).is_some()
        });
    };
    appears("fan-1-0", cx);
    assert!(cx.debug_bounds("fan-1-0").unwrap().size.height >= px(touch::TARGET));
    cx.simulate_keystrokes("escape");
    run(&view, Command::ChooseColumns, cx);
    appears("choose-column-1", cx);
    let line = |name, cx: &mut VisualTestContext| cx.debug_bounds(name).unwrap();
    let (first, second) = (line("choose-column-0", cx), line("choose-column-1", cx));
    assert!(first.size.height >= px(touch::TARGET) && first.bottom() <= second.top());
    cx.simulate_keystrokes("escape");
    // Chosen by hand, so the mouse does not end it, and neither does it come when it is off.
    let first = row(0, cx);
    cx.simulate_mouse_move(first, None, gpui::Modifiers::default());
    cx.simulate_mouse_move(first + point(px(90.), px(0.)), None, gpui::Modifiers::default());
    assert!(touch::is_on());
    cx.update(|_, cx| change_settings(|settings| settings.touch = Touch::Off, cx));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("tab-0").unwrap().size.height, small);
    let first = row(0, cx);
    tap(&view, first, cx);
    wait(CALM * 2, cx);
    assert!(!touch::is_on());
}

#[gpui::test]
fn taps_add_to_the_selection_when_several_are_wanted(cx: &mut TestAppContext) {
    let (_folder, view, cx) = window(&["a", "b", "c"], cx);
    cx.update(|_, cx| change_settings(|settings| settings.touch = Touch::On, cx));
    cx.run_until_parked();
    let tap_on = |at: usize, cx: &mut VisualTestContext| {
        let at = row(at, cx);
        tap(&view, at, cx);
        // Two quick taps would open.
        std::thread::sleep(Duration::from_millis(450));
    };
    tap_on(0, cx);
    tap_on(1, cx);
    assert_eq!(facts(&view, cx).1, 1);
    let several = cx.debug_bounds("touch-several").unwrap().center();
    tap(&view, several, cx);
    tap_on(2, cx);
    assert_eq!(facts(&view, cx).1, 2);
    tap_on(2, cx);
    assert_eq!(facts(&view, cx).1, 1);
}

#[gpui::test]
fn holding_opens_the_menu_and_holding_and_moving_drags(cx: &mut TestAppContext) {
    let (_folder, view, cx) = window(&["a", "b"], cx);
    let (first, second) = (row(0, cx), row(1, cx));
    let hold = |cx: &mut VisualTestContext| {
        finger(&view, 1, Does::Touch, first, cx);
        wait(Duration::from_millis(600), cx);
    };
    hold(cx);
    assert_eq!(facts(&view, cx).1, 1);
    assert!(cx.debug_bounds("menus.delete").is_none());
    // It shakes a little.
    finger(&view, 1, Does::Move, first + point(px(3.), px(0.)), cx);
    finger(&view, 1, Does::Lift, first, cx);
    until(cx, |cx| cx.debug_bounds("menus.delete").is_some());
    cx.simulate_keystrokes("escape");

    hold(cx);
    finger(&view, 1, Does::Move, first + point(px(0.), px(20.)), cx);
    finger(&view, 1, Does::Move, second, cx);
    finger(&view, 1, Does::Move, second + point(px(2.), px(0.)), cx);
    finger(&view, 1, Does::Lift, second, cx);
    until(cx, |cx| cx.debug_bounds("menus.drop.move").is_some());
    cx.simulate_keystrokes("escape");

    // Windows takes the finger away: no menu, and nothing goes on.
    hold(cx);
    finger(&view, 1, Does::Lose, first, cx);
    assert!(cx.debug_bounds("menus.delete").is_none());
}

#[gpui::test]
fn a_finger_scrolls_and_sideways_goes_back_once(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..60).map(|at| format!("{at:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (folder, view, cx) = window(&names, cx);
    let middle = cx.debug_bounds("front").unwrap().center();
    drag(&view, middle, point(px(0.), px(-200.)), cx);
    // What is at the top now is not the first folder.
    let first = row(0, cx);
    tap(&view, first, cx);
    tap(&view, first, cx);
    until(cx, |cx| place(&view, cx) != Place::Folder(folder.0.join("here")));
    assert_ne!(place(&view, cx), Place::Folder(folder.0.join("here/00")));

    drag(&view, middle, point(px(300.), px(4.)), cx);
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("here")));
    // The finger is gone, and the movement glides on.
    run(&view, Command::Action(ActionId::GoForward), cx);
    let now = place(&view, cx);
    for _ in 0..10 {
        let delta = ScrollDelta::Pixels(point(px(60.), px(0.)));
        let source = ScrollSource::Touch;
        cx.simulate_event(ScrollEvent {
            position: middle,
            delta,
            touch_phase: TouchPhase::Moved,
            source,
            ..Default::default()
        });
    }
    assert_eq!(place(&view, cx), now);
}

#[gpui::test]
fn two_fingers_change_the_icons_and_open_the_sheets(cx: &mut TestAppContext) {
    let (_folder, view, cx) = window(&["a", "b"], cx);
    cx.update(|_, cx| {
        change_settings(|settings| (settings.remember_views, settings.open_as) = (false, ViewAs::Icons), cx)
    });
    let shown = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, cx| {
            let shown = view.active_pane().unwrap().shown_folder().unwrap().read(cx).view(cx);
            let icons = Backend::engine(cx).settings.read(|settings| settings.icon_size);
            (shown.view_as, f32::from(icons), view.fan.open.end())
        })
    };
    until(cx, |cx| shown(cx).0 == ViewAs::Icons);
    let (as_icons, icons, _) = shown(cx);
    let middle = cx.debug_bounds("front").unwrap().center();
    let beside = |x: f32, y: f32| middle + point(px(x), px(y));
    let two = |from: [(f32, f32); 2], to: [(f32, f32); 2], cx: &mut VisualTestContext| {
        for step in 0..=21 {
            let does = [Does::Touch, Does::Move, Does::Lift][usize::from(step > 0) + usize::from(step > 20)];
            let part = step.min(20) as f32 / 20.;
            for (id, (from, to)) in from.into_iter().zip(to).enumerate() {
                let at = beside(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
                finger(&view, id as u32, does, at, cx);
            }
        }
    };
    two([(-50., 0.), (50., 0.)], [(-75., 0.), (75., 0.)], cx);
    // The size is kept a moment later.
    wait(Duration::from_secs(2), cx);
    let (_, now, open) = shown(cx);
    assert!((now - icons * 1.5).abs() < 3. && open == 0., "{icons} became {now}");
    two([(-50., 0.), (50., 0.)], [(-50., 200.), (50., 200.)], cx);
    assert_eq!(shown(cx), (as_icons, now, 1.));
    two([(-50., 0.), (50., 0.)], [(-50., -200.), (50., -200.)], cx);
    assert_eq!(shown(cx).2, 0.);
}
