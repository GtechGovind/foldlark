//! The panel, with the plugin's answers given by hand. The program itself is tested in `plugins/sharing/tests`.

use std::fs;

use backend_core::settings::KnownDevice;
use backend_engine::sharing::{Kind, Known, Page as Open, Request};
use gpui::TestAppContext;

use super::{test_place::Test, *};
use crate::app::Command;

fn phone() -> Device {
    Device { id: "abcd".into(), name: "Pixel".into(), kind: Kind::Phone, known: None }
}

fn request(id: u64) -> Nearby {
    request_of(id, Met::Stranger)
}

fn request_of(id: u64, met: Met) -> Nearby {
    let names = vec!["a.jpg".into(), "b.jpg".into()];
    let (from, code) = ("Pixel".into(), "1234".into());
    Nearby::Request(Request { id, from, kind: Kind::Phone, code, met, names, count: 3, bytes: 2048 })
}

#[gpui::test]
fn devices_do_not_move_when_others_come(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let device = |id: &str| Device { id: id.into(), ..phone() };
    test.share(&[]);
    test.hear(Nearby::Devices(vec![device("m")]));
    test.hear(Nearby::Devices(vec![device("a"), device("m"), device("z")]));
    test.hear(Nearby::Devices(vec![device("a"), device("b"), device("m")]));
    let order: Vec<_> = test.view.read_with(test.cx, |view, _| view.devices.iter().map(|one| one.id.clone()).collect());
    assert_eq!(order, ["b", "a", "m"]);
}

fn receiving(request: u64, step: Step) -> Nearby {
    Nearby::Receiving { request, step }
}

#[gpui::test]
fn without_the_plugin_the_panel_says_so_and_can_try_again(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&["a.txt"]);
    test.until("the program is missing", |view| view.limits == ["plugin_missing"]);
    assert!(test.shows("sharing-limit") && test.shows("sharing-windows") && test.shows("sharing-code"));
    test.click("sharing-look-again");
    test.until("it is said again", |view| view.limits == ["plugin_missing"]);
    test.click("sharing-code");
    test.until("the page cannot open", |view| view.page.as_ref().is_some_and(|page| page.has_ended));
    assert!(test.heard().contains("The page cannot be opened"));
    test.click("sharing-page-again");
    test.until("nor again", |view| view.page.as_ref().is_some_and(|page| page.has_ended));
    test.click("sharing-page-close");
    assert!(test.shows("sharing-code") && !test.shows("sharing-page-state"));
    test.press("escape");
    assert!(!test.shows("sharing-panel"));
    test.view.read_with(test.cx, |view, _| assert!(view.around.is_none() && view.items.is_empty()));
}

#[gpui::test]
fn a_device_is_sent_to_and_a_failure_can_be_tried_again(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&["a.txt", "b.txt"]);
    test.hear(Nearby::Devices(vec![phone()]));
    let heard = test.heard();
    assert!(heard.contains("Send to Pixel") && heard.contains("Share 2 items"), "{heard}");
    test.click("sharing-device");
    test.until("it fails without the program", |view| !view.is_working() && view.works.len() == 1);
    assert_eq!(test.states(), [State::Running(Step::Failed("plugin_missing".into()))]);
    assert!(test.heard().contains("Not sent to Pixel"));
    test.click("sharing-retry");
    test.until("once more", |view| !view.is_working() && view.works.len() == 1);

    // As it goes with the program.
    let id = test.view.read_with(test.cx, |view, _| view.works[0].id);
    let step = |test: &mut Test, step| {
        test.view.update(test.cx, |view, cx| view.step(id, step, cx));
        test.heard()
    };
    let heard = step(&mut test, Step::Waiting { code: "4321".into(), met: Met::Stranger });
    assert!(heard.contains("Waiting for Pixel") && heard.contains("4321"), "{heard}");
    let heard = step(&mut test, Step::Moving { done: 1024, total: 2048 });
    assert!(heard.contains("Sending to Pixel") && heard.contains("1.0 KB of 2.0 KB"), "{heard}");
    // It goes on without the panel, and the card leads back.
    test.click("sharing-hide");
    let heard = test.heard();
    assert!(!test.shows("sharing-panel") && heard.contains("Sending to Pixel, 50%"), "{heard}");
    test.click("sharing-card");
    assert!(step(&mut test, Step::Done { files: 2, first: None }).contains("Sent to Pixel"));
    test.click("sharing-close");
    assert!(!test.shows("sharing-work"));
}

#[gpui::test]
fn without_files_the_user_chooses_them_first(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&[]);
    test.hear(Nearby::Devices(vec![phone()]));
    test.click("sharing-device");
    let file = test.root.join("chosen.txt");
    assert!(test.states().is_empty());
    // Changing one's mind does nothing.
    test.cx.simulate_path_prompt_response(|_| None);
    test.draw();
    assert!(test.states().is_empty());
    test.click("sharing-device");
    test.cx.simulate_path_prompt_response(|_| Some(vec![file.clone()]));
    test.until("it is sent", |view| view.works.len() == 1);
    test.view.read_with(test.cx, |view, _| assert_eq!(*view.items, [file]));
    assert!(test.heard().contains("Share chosen.txt"));
    // Windows' own window cannot open in a test, which the panel says.
    fs::write(test.root.join("chosen.txt"), "x").unwrap();
    // Nobody is there to take it. Until that is clear, the rows still move under the mouse.
    test.until("the sending has ended", |view| !view.works.iter().any(|work| work.is_running()));
    test.click("sharing-windows");
    test.until("Windows is told", |view| view.limits.iter().any(|code| code == "no_windows_sharing"));
}

#[gpui::test]
fn a_request_opens_the_panel_and_nothing_is_taken_without_a_yes(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.hear(request(7));
    let heard = test.heard();
    for part in ["Pixel wants to send 3 files", "a.jpg, b.jpg", "2.0 KB", "1234"] {
        assert!(heard.contains(part), "{part}: {heard}");
    }
    // The keyboard stays where it was, so that a key pressed now answers nothing.
    test.press("enter");
    assert_eq!(test.states(), [State::Asking]);
    // This line comes later and makes the panel higher.
    test.until("the state of Windows", |view| view.windows_receiving.is_some());
    test.click("sharing-decline");
    assert!(!test.shows("sharing-work") && test.shows("sharing-panel"));

    test.hear(request(8));
    // What comes in is not cut off by a new start.
    test.view.update(test.cx, |view, cx| {
        view.around.as_mut().unwrap().search = false;
        view.follow(cx);
        assert!(!view.around.as_ref().unwrap().search);
    });
    test.view.update(test.cx, |view, _| view.works[0].state = State::Running(Step::Moving { done: 0, total: 2048 }));
    test.hear(receiving(8, Step::Moving { done: 512, total: 2048 }));
    assert!(test.heard().contains("Receiving from Pixel"));
    assert!(test.cx.update(|_, cx| is_working(cx)));
    let first = test.root.join("a.jpg");
    test.hear(receiving(8, Step::Done { files: 3, first: Some(first.clone()) }));
    assert!(test.heard().contains("Pixel sent 3 files"));
    test.click("sharing-show");
    assert!(matches!(&test.asked.borrow()[..], [Command::Reveal(path)] if *path == first));
    // Late news about something unknown.
    test.hear(receiving(99, Step::Failed("damaged".into())));
    assert_eq!(test.states().len(), 1);
}

#[gpui::test]
fn what_comes_late_does_not_move_the_answers(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&[]);
    test.view.update(test.cx, |view, _| view.windows_receiving = None);
    test.hear(request(1));
    let accept = test.cx.debug_bounds("sharing-accept").unwrap();
    test.view.update(test.cx, |view, cx| {
        view.windows_receiving = Some(Receiving::Off);
        cx.notify();
    });
    test.hear(Nearby::Limited("no_bluetooth".into()));
    test.hear(Nearby::Devices(vec![phone()]));
    assert!(test.shows("sharing-limit") && test.shows("sharing-device"));
    assert!(test.view.read_with(test.cx, |view, _| view.windows_receiving.is_some()));
    assert_eq!(test.cx.debug_bounds("sharing-accept").unwrap(), accept);
}

#[gpui::test]
fn closing_the_panel_says_no_and_a_lost_connection_is_told(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&[]);
    test.hear(request(1));
    test.press("escape");
    assert!(!test.shows("sharing-panel") && test.states().is_empty() && !test.shows("sharing-card"));
    test.hear(request(2));
    test.hear(receiving(2, Step::Failed("connection_lost".into())));
    let heard = test.heard();
    assert!(heard.contains("Nothing arrived from Pixel") && heard.contains("connection was lost"), "{heard}");
}

#[gpui::test]
fn what_runs_goes_on_without_a_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.hear(request(1));
    test.view.update(test.cx, |view, _| view.works[0].state = State::Running(Step::Moving { done: 0, total: 2048 }));
    test.hear(request(2));
    test.cx.update(|window, _| window.remove_window());
    test.cx.run_until_parked();
    let app = &mut test.cx.cx;
    assert!(app.update(window_closed));
    test.view.read_with(app, |view, _| {
        // Nobody could answer the other one.
        assert_eq!(view.works.len(), 1);
        assert!(view.around.is_some() && view.shown_in.is_none());
    });
    test.view.update(app, |view, cx| view.heard(receiving(1, Step::Done { files: 3, first: None }), false, cx));
    assert!(!app.update(window_closed));
    // Nobody can see this PC any more. The next window tells what came.
    test.view.read_with(app, |view, _| assert!(view.around.is_none() && view.works.len() == 1));
}

#[gpui::test]
fn the_page_shows_its_code_until_a_phone_opens_it(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&["old.txt"]);
    test.view.update(test.cx, |view, _| view.page = Some(Page::new(view.items.clone())));
    // A code for the old files would give away the wrong ones.
    test.share(&["a.txt"]);
    test.view.read_with(test.cx, |view, _| assert!(view.page.is_none()));
    test.view.update(test.cx, |view, _| view.page = Some(Page::new(view.items.clone())));
    let address = "http://127.0.0.1:1/secret".to_owned();
    test.page_says(Nearby::Page(Open { address, picture: vec![vec![true, false]; 2], open_for: 600 }));
    assert!(test.shows("sharing-qr") && !test.shows("sharing-code"));
    assert!(!test.heard().contains("secret"));
    test.page_says(Nearby::Opened { by: "iPhone".into(), code: "7788".into() });
    let heard = test.heard();
    assert!(!test.shows("sharing-qr") && heard.contains("iPhone has opened the page") && heard.contains("7788"));
    test.page_says(Nearby::Giving(Step::Moving { done: 1, total: 4 }));
    test.click("sharing-hide");
    assert!(test.heard().contains("Sending to iPhone, 25%"));
    test.click("sharing-card");
    // A phone that lost the connection may take it again.
    test.page_says(Nearby::Giving(Step::Failed("connection_lost".into())));
    assert!(test.heard().contains("Not sent to iPhone"));
    test.page_says(Nearby::Giving(Step::Done { files: 1, first: None }));
    test.view.update(test.cx, |view, _| view.page.as_mut().unwrap().has_ended = true);
    assert!(test.heard().contains("Sent to iPhone"));
    // A new code for the next phone.
    assert!(test.shows("sharing-page-again"));
    test.click("sharing-hide");
    test.view.read_with(test.cx, |view, _| assert!(view.page.is_none()));
}

#[gpui::test]
fn others_see_this_pc_only_with_the_panel_or_the_setting(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let is_seen = |test: &mut Test| test.view.read_with(test.cx, |view, _| view.around.is_some());
    test.cx.update(|_, cx| follow(cx));
    assert!(!is_seen(&mut test));
    test.share(&[]);
    assert!(is_seen(&mut test));
    test.press("escape");
    assert!(!is_seen(&mut test));
    test.cx.update(|_, cx| flow::receive_always(true, cx));
    test.cx.run_until_parked();
    test.cx.update(|_, cx| follow(cx));
    assert!(is_seen(&mut test));
    test.cx.update(|_, cx| flow::receive_always(false, cx));
    test.cx.run_until_parked();
    test.cx.update(|_, cx| follow(cx));
    assert!(!is_seen(&mut test));
}

#[test]
fn every_reason_has_its_own_words() {
    let plugin = [
        "no_network",
        "no_bluetooth",
        "not_visible",
        "no_search",
        "not_reachable",
        "refused",
        "no_answer",
        "cancelled",
        "cancelled_there",
        "connection_lost",
        "damaged",
        "disk_full",
        "disk_full_there",
        "not_supported_there",
        "handshake_failed",
        "crypto_failed",
        "too_many",
        "name_too_long",
        "file_changed",
        "folder_locked",
        "folder_missing",
        "write_failed",
        "cloud_only",
        "not_found",
        "access_denied",
        "plugin_missing",
        "plugin_gave_up",
    ];
    let failed = words::problem("failed");
    assert!(!failed.starts_with("sharing."));
    for code in plugin {
        let text = words::problem(code);
        assert!(text != failed && !text.starts_with("sharing."), "{code}: {text}");
    }
}

fn known(test: &mut Test) -> Vec<KnownDevice> {
    test.cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.known_devices.clone()))
}

#[gpui::test]
fn a_pc_is_remembered_and_only_a_trusted_one_needs_no_yes(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let id = format!("panel-{}", std::process::id());
    let key = serde_json::from_str("\"key\"").unwrap();
    test.hear(request_of(1, Met::New(Known { id: id.clone(), key })));
    assert!(test.heard().contains("Code 1234 on both screens") && !test.shows("sharing-remember"));
    test.click("sharing-accept");
    test.hear(receiving(1, Step::Done { files: 3, first: None }));
    let heard = test.heard();
    assert!(heard.contains("If both PCs showed 1234, press Remember on both"), "{heard}");
    test.click("sharing-remember");
    assert!(test.heard().contains("Remembered. ") && !test.shows("sharing-remember"));
    // The search begins anew, so that both see that they know each other.
    let of = id.clone();
    test.until("it is known", move |view| view.around.as_ref().is_some_and(|around| around.known == [of.clone()]));
    let device = KnownDevice { id: id.clone(), name: "Pixel".into(), is_trusted: false };
    assert_eq!(known(&mut test), [device]);

    test.hear(Nearby::Devices(vec![Device { known: Some(id.clone()), ..phone() }]));
    assert!(test.heard().contains("Remembered device"));
    test.hear(request_of(2, Met::Known(id.clone())));
    let heard = test.heard();
    assert!(test.shows("sharing-accept") && !heard.contains("Code 1234"), "{heard}");
    test.click("sharing-decline");
    test.cx.update(|_, cx| app::change_settings(|settings| settings.known_devices[0].is_trusted = true, cx));
    test.hear(request_of(3, Met::Known(id.clone())));
    // Without the program the answer fails, sooner or later.
    assert!(matches!(test.states()[..], [_, State::Running(Step::Moving { done: 0, .. } | Step::Failed(_))]));
    // Nobody else gets in with it.
    test.hear(request_of(4, Met::Known("other".into())));
    test.hear(request_of(5, Met::Stranger));
    assert_eq!(test.states().iter().filter(|state| **state == State::Asking).count(), 2);
    let forgetting = test.cx.update(|_, cx| Backend::engine(cx).sharing.forget(&id)).unwrap();
    assert_eq!(forgetting.next_blocking(), None);
}

#[gpui::test]
fn an_answer_that_fails_late_does_not_hide_what_has_arrived(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.hear(request(1));
    let done = Step::Done { files: 3, first: None };
    // Both at once, so that the answer can only fail after the end. It does, because there is no program.
    test.view.update(test.cx, |view, cx| {
        let id = view.works[0].id;
        view.accept(id, cx);
        view.step(id, done.clone(), cx);
    });
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        test.cx.run_until_parked();
    }
    assert_eq!(test.states(), [State::Running(done)]);
}

#[gpui::test]
fn after_a_break_it_goes_on_with_the_device_that_came_back(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.share(&["a.txt"]);
    test.hear(Nearby::Devices(vec![phone()]));
    test.click("sharing-device");
    test.until("it fails without the program", |view| !view.is_working() && view.works.len() == 1);
    let id = test.view.read_with(test.cx, |view, _| view.works[0].id);
    test.view.update(test.cx, |view, cx| view.step(id, Step::Failed("can_go_on".into()), cx));
    assert!(test.heard().contains("they go on from there"));
    let device = |id: &str, name: &str| Device { id: id.into(), name: name.into(), ..phone() };
    test.hear(Nearby::Devices(vec![device("other", "Tablet"), device("new", "Pixel")]));
    test.click("sharing-retry");
    let to = test.view.read_with(test.cx, |view, _| match &view.works[0].what {
        What::Send { device, .. } => device.id.clone(),
        What::Receive { .. } => panic!(),
    });
    assert_eq!(to, "new");
    // A number that somebody else has now, and phones without a name, are not taken for the old one.
    let id = test.view.read_with(test.cx, |view, _| view.works[0].id);
    test.view.update(test.cx, |view, cx| view.step(id, Step::Failed("can_go_on".into()), cx));
    let sent_to = |test: &mut Test, old: Device, now: Device| {
        test.hear(Nearby::Devices(vec![now]));
        test.view.update(test.cx, |view, cx| {
            view.works.clear();
            view.send_again(old, cx);
            match &view.works[0].what {
                What::Send { device, .. } => device.clone(),
                What::Receive { .. } => panic!(),
            }
        })
    };
    let known = Device { known: Some("k".into()), ..device("same", "Desk") };
    assert_eq!(sent_to(&mut test, known.clone(), device("same", "Desk")), known);
    assert_eq!(sent_to(&mut test, device("old", ""), device("new", "")), device("old", ""));
}
