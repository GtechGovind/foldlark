//! Adding, opening, changing and removing servers. No test here speaks with one: what a server answers is given to
//! the window as the engine would.

use backend_core::{
    actions::{ActionId, Needs},
    navigation::remote_path,
    settings::{Server, ServerKind},
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::WindowExt;

use super::*;
use crate::{
    app::Command,
    window::tests::{go, place, run, spoken, start, until},
};

fn add(name: &str, kind: ServerKind, cx: &mut VisualTestContext) {
    let server =
        Server { name: name.into(), kind, host: "127.0.0.1".into(), user: "window-test".into(), ..Server::default() };
    cx.update(|_, cx| Backend::engine(cx).settings.try_out(|settings| settings.servers.push(server)));
}

fn answered(view: &Entity<MainWindow>, answer: Connected, then: Arrive, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.server_answered("Office".into(), then, answer, window, cx));
    });
    cx.run_until_parked();
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let area = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on the screen"));
    cx.simulate_click(area.center(), Modifiers::default());
    cx.run_until_parked();
}

fn says(text: &str, cx: &mut VisualTestContext) -> bool {
    spoken(cx).iter().any(|node| node["label"].as_str().is_some_and(|label| label.contains(text)))
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

fn servers(cx: &mut VisualTestContext) -> Vec<Server> {
    cx.update(|_, cx| Backend::engine(cx).remote.servers())
}

#[gpui::test]
fn a_server_is_added_with_the_keyboard_and_mistakes_can_be_corrected(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    // The drives can still come in above the button and move it.
    until(cx, |cx| {
        click("connect-to-server", cx);
        has_dialog(cx)
    });
    assert!(says("Connect to a server", cx));
    cx.simulate_input("Of/fice");
    cx.simulate_keystrokes("enter");
    assert!(says("Give it a name without", cx) && servers(cx).is_empty());
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("Office");
    cx.simulate_keystrokes("enter");
    assert!(says("A user name is needed", cx));
    // The address, with everything in it.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("window-test@127.0.0.1:1/docs");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| !servers(cx).is_empty());
    let own = servers(cx).remove(0);
    assert_eq!((own.name.as_str(), own.host.as_str(), own.port), ("Office", "127.0.0.1", Some(1)));
    assert_eq!((own.user.as_str(), own.folder.as_str()), ("window-test", "docs"));
    // Nothing answers there, or the plugin is not built. Both are told, with ways on.
    until(cx, |cx| says("Office could not be opened", cx));
    click("servers-change", cx);
    assert!(says("Change Office", cx));
    click("servers-no", cx);
    assert!(!has_dialog(cx));
    assert_eq!(place(&view, cx), Place::Home);
}

#[gpui::test]
fn an_open_connection_is_said_in_words_everywhere(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    add("Office", ServerKind::Ftp, cx);
    assert!(says("Office, Not private", cx));
    run(&view, Command::EditServer(None), cx);
    assert!(!says("Everybody on the way", cx));
    click("servers-no", cx);
    run(&view, Command::EditServer(Some("Office".into())), cx);
    assert!(says("Everybody on the way", cx));
    click("servers-no", cx);
    answered(&view, Connected::NeedsPassword { was_wrong: true }, Arrive::Here, cx);
    assert!(says("did not accept the last one", cx) && says("This connection is not private", cx));
    // An empty password is no answer.
    click("servers-yes", cx);
    assert!(has_dialog(cx));
    cx.simulate_keystrokes("escape");
    assert!(!has_dialog(cx));
}

#[gpui::test]
fn another_identity_is_never_accepted_by_enter(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    add("Office", ServerKind::Sftp, cx);
    let identity = |is_changed| Connected::Identity { shown: "SHA256:abc".into(), is_changed };
    let trusted = |cx: &mut VisualTestContext| servers(cx).remove(0).identity;
    answered(&view, identity(true), Arrive::Here, cx);
    assert!(says("Office is not the server it was", cx) && says("SHA256:abc", cx));
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!has_dialog(cx));
    assert_eq!(trusted(cx), None);
    answered(&view, identity(false), Arrive::Here, cx);
    assert!(says("Is this the right server?", cx));
    click("servers-yes", cx);
    assert_eq!(trusted(cx).as_deref(), Some("SHA256:abc"));
}

#[gpui::test]
fn a_folder_that_was_not_shown_offers_to_sign_in(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    let folder = remote_path("Nobody", "docs");
    go(&view, &folder, cx);
    // It is not on the list, so signing in begins with adding it.
    until(cx, |cx| cx.debug_bounds("sign-in").is_some());
    assert!(says("This server is no longer on your list", cx));
    click("sign-in", cx);
    assert!(says("Connect to a server", cx));
    click("servers-no", cx);
    // Other programs cannot see it.
    let blocked = |id: ActionId, cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.update(cx, |view, cx| id.action().blocked_by(&view.situation(false, cx))))
    };
    assert_eq!(blocked(ActionId::OpenTerminal, cx), Some(Needs::OnThisPc));
    assert_eq!(blocked(ActionId::NewFolder, cx), None);
}

#[gpui::test]
fn a_server_opens_here_or_in_a_tab_and_can_be_removed(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    add("Office", ServerKind::Sftp, cx);
    let folder = remote_path("Office", "docs");
    answered(&view, Connected::To(folder.clone()), Arrive::InNewTab, cx);
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
    assert_eq!(place(&view, cx), Place::Home);
    answered(&view, Connected::To(folder.clone()), Arrive::Here, cx);
    assert_eq!(place(&view, cx), Place::Folder(folder));
    run(&view, Command::RemoveServer("Office".into()), cx);
    assert!(says("Remove Office?", cx));
    // The safe answer has the keyboard.
    cx.simulate_keystrokes("escape");
    assert_eq!(servers(cx).len(), 1);
    run(&view, Command::RemoveServer("Office".into()), cx);
    click("servers-yes", cx);
    assert!(servers(cx).is_empty() && !has_dialog(cx));
}

#[gpui::test]
fn enter_on_a_choice_of_the_form_makes_that_choice_only(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    run(&view, Command::EditServer(None), cx);
    assert!(!says("Access key", cx));
    // From the name back to the last kind.
    cx.simulate_keystrokes("shift-tab enter");
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
    cx.run_until_parked();
    assert!(has_dialog(cx) && says("Access key", cx));
    // Saving would have told that something is missing.
    assert!(!says("Give it a name", cx) && servers(cx).is_empty());
}
