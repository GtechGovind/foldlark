use std::process::Command as Program;

use backend_core::{actions::ActionId, navigation::Place};
use gpui::{TestAppContext, px, size};

use crate::{
    app::Command,
    window::tests::{messages, place, run, start, until},
};

#[gpui::test]
fn a_link_says_where_it_leads_and_goes_there_or_stays(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("here")));
    cx.simulate_resize(size(px(1440.), px(900.)));
    let (target, link) = (folder.make("target"), folder.0.join("here").join("link"));
    let made = Program::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&target).output().unwrap();
    assert!(made.status.success());
    let select = |cx: &mut gpui::VisualTestContext| {
        run(&view, Command::Reveal(link.clone()), cx);
        until(cx, |cx| view.update(cx, |view, cx| view.selected(cx) == [link.clone()]));
    };
    run(&view, Command::Action(ActionId::Refresh), cx);
    select(cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.details.target.is_some()));
    assert!(view.read_with(cx, |view, _| view.details.target.as_ref().unwrap().ends_with("target")));
    // Opening it stays on the way through the link. Going to its target does not.
    run(&view, Command::Action(ActionId::Open), cx);
    until(cx, |cx| place(&view, cx) == Place::Folder(link.clone()));
    run(&view, Command::Action(ActionId::GoBack), cx);
    select(cx);
    run(&view, Command::Action(ActionId::GoToTarget), cx);
    until(cx, |cx| matches!(place(&view, cx), Place::Folder(now) if now.ends_with("target") && now != link));

    // A link to nothing says so, and nobody moves.
    run(&view, Command::Action(ActionId::GoBack), cx);
    std::fs::remove_dir(&target).unwrap();
    select(cx);
    let before = messages(cx);
    run(&view, Command::Action(ActionId::GoToTarget), cx);
    until(cx, |cx| messages(cx) > before);
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("here")));
    std::fs::remove_dir(&link).unwrap();
}
