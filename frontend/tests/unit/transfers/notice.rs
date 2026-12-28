use gpui::TestAppContext;

use super::{
    notice::Told,
    test_place::{Folder, Test},
    *,
};

/// Ends a copy that began `ago`, with or without the window in front.
fn end(test: &mut Test, ago: Duration, in_front: bool) -> usize {
    test.view.update_in(test.cx, |view, window, cx| {
        let task = Task::Copy { items: vec![r"C:\made up\a.txt".into()], to: r"C:\made up\Photos".into() };
        let mut work = Work::new(77, task, None);
        work.started = std::time::Instant::now().checked_sub(ago).unwrap();
        view.works.push(work);
        window.activate_window();
        cx.notify();
    });
    test.cx.run_until_parked();
    if !in_front {
        test.cx.deactivate_window();
    }
    test.view.update_in(test.cx, |view, window, cx| {
        view.heard(77, Event::Finished(Summary { done: 1, ..Summary::default() }), Some(window), cx);
    });
    test.cx.run_until_parked();
    test.cx.update(|_, cx| cx.default_global::<Told>().0.len())
}

#[gpui::test]
fn only_long_work_behind_other_apps_is_told_and_only_once(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    let long = Duration::from_secs(60);
    assert_eq!(end(&mut test, long, true), 0);
    assert_eq!(end(&mut test, Duration::from_secs(1), false), 0);
    assert_eq!(end(&mut test, long, false), 1);
    test.cx.update(|_, cx| {
        assert_eq!(cx.global::<Told>().0, [["Done", "Copying a.txt to Photos"]]);
        crate::app::change_settings(|settings| settings.tell_when_done = false, cx);
    });
    assert_eq!(end(&mut test, long, false), 1);
}
