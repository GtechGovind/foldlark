use gpui::{KeyUpEvent, Keystroke, TestAppContext};

use super::*;
use crate::window::tests::{start, until};

#[test]
fn a_few_names_and_the_number_of_the_rest() {
    let names = |count: usize| (1..=count).map(|at| format!("{at}.txt")).collect::<Vec<_>>();
    assert_eq!(some(&names(1)), "1.txt");
    assert_eq!(some(&names(3)), "1.txt, 2.txt, 3.txt");
    assert_eq!(some(&names(5)), "1.txt, 2.txt, 3.txt and 2 more");
    let odd = ["{count}{}", "b", "c", "d"].map(String::from);
    assert_eq!(some(&odd), "{count}{}, b, c and 1 more");
}

/// "Burn everything" is not pressed here, because it opens the window of Windows.
#[gpui::test]
fn enter_shows_the_files_from_earlier_and_burns_nothing(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("work")));
    let waiting = folder.make("waiting");
    view.update_in(cx, |_, window, cx| {
        MainWindow::ask_about_others(waiting.clone(), &["old.txt".into()], window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("burn-all").is_some() && cx.debug_bounds("burn-show").is_some());
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    until(cx, |cx| {
        view.read_with(cx, |view, _| view.current()).is_some_and(|(_, at)| at == Place::Folder(waiting.clone()))
    });
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}
