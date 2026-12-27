use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use backend_core::{home::When, navigation::Place, settings::Theme};
use backend_engine::{
    Engine,
    home::{PinState, SuggestedApp},
};
use gpui::{
    AppContext, Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};
use gpui_component::Root;

use super::*;
use crate::{
    app::Command,
    ui::{text::t, theme},
};

/// A fresh folder under the system temp folder that removes itself.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("home-view-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A worker may hold the database for another moment.
        for _ in 0..200 {
            if fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

type Commands = Rc<RefCell<Vec<Command>>>;

/// Home in a headless window, not listening to the engine, so only the test decides what it shows.
fn home<'a>(
    folder: &TestFolder,
    cx: &'a mut TestAppContext,
) -> (Entity<HomeView>, Commands, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(Theme::Dark, cx);
        Backend::install(Engine::new(&folder.0), cx);
    });
    // The engine answers from its own threads.
    cx.executor().allow_parking();
    // The rules are loaded before Home shows anything, so tests wait for them too.
    let engine = cx.update(|cx| Backend::engine(cx).home);
    engine.watch_pins().recv_blocking().unwrap();
    let commands = Commands::default();
    let sent = commands.clone();
    let mut home = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let run: Run = Rc::new(move |command, _, _| sent.borrow_mut().push(command));
        let view = cx.new(|cx| {
            let mut view = HomeView::new(run, window, cx);
            view.stop();
            view._pins_task = Task::ready(());
            view
        });
        home = Some(view.clone());
        Root::new(view, window, cx)
    });
    (home.unwrap(), commands, cx)
}

/// Lets go of the database, so that the folder can be removed.
fn close(view: &Entity<HomeView>, folder: &TestFolder, cx: &mut VisualTestContext) {
    let unused = Engine::new(&folder.0);
    view.update(cx, |view, cx| {
        view.stop();
        view.engine = unused.home.clone();
        Backend::install(unused, cx);
    });
}

impl HomeView {
    fn stop(&mut self) {
        self.page_task = Task::ready(());
        self.drives_task = Task::ready(());
    }
}

fn item(path: &str, reason: Reason) -> SuggestedItem {
    SuggestedItem { path: path.into(), reason, used: Some(SystemTime::now() - Duration::from_secs(18 * 60 + 5)) }
}

fn page() -> Page {
    Page {
        files: vec![
            item(r"C:\work\plan.docx", Reason::Edited(When::Today)),
            item(r"C:\private\notes.txt", Reason::Opened(When::Yesterday)),
            item(r"C:\work\bill.pdf", Reason::OpenedOften(4)),
        ],
        folders: vec![
            item(r"C:\work", Reason::FilesUsedInside(2)),
            item(r"C:\private\deep", Reason::Opened(When::DaysAgo(3))),
        ],
        apps: vec![SuggestedApp { id: "App.One".into(), name: "one".into(), reason: Reason::Opened(When::Today) }],
        is_complete: true,
    }
}

fn show(view: &Entity<HomeView>, page: Page, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.show_page(HomeEvent::Page(page), cx));
    cx.run_until_parked();
}

fn pin(path: &str, state: PinState) -> Pin {
    Pin { path: path.into(), kind: ItemKind::Folder, state }
}

fn names(list: &[Rc<Item>]) -> Vec<&str> {
    list.iter().map(|item| item.name.as_ref()).collect()
}

/// Lets worker threads and the window work until `done`.
fn wait(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let started = Instant::now();
    while !done(cx) {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn every_suggestion_shows_its_reason_and_opens(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.read_with(cx, |view, _| {
        let reasons: Vec<&str> = view.files.iter().map(|file| file.reason.as_ref()).collect();
        assert_eq!(reasons, ["Edited today", "Opened yesterday", "Opened on 4 of the last 30 days"]);
        assert_eq!((view.files[0].age.as_ref(), view.files[0].place.as_ref()), ("18 min", r"C:\work"));
        assert_eq!(view.folders[0].reason, "2 files used in the last 7 days");
        assert_eq!((view.apps[0].reason.as_ref(), view.apps[0].letter.as_ref()), ("Used today", "O"));
    });
    for row in ["home-file-row-0", "home-folder-row-0", "home-app-row-0"] {
        let bounds = cx.debug_bounds(row).unwrap();
        cx.simulate_click(bounds.origin + point(px(40.), px(20.)), Modifiers::default());
    }
    let sent = commands.borrow();
    assert!(matches!(&sent[0], Command::Open(files) if files[0].as_os_str() == r"C:\work\plan.docx"));
    assert!(matches!(&sent[1], Command::Go(Place::Folder(folder)) if folder.as_os_str() == r"C:\work"));
    assert!(matches!(&sent[2], Command::StartApp(id) if id == "App.One"));
    close(&view, &folder, cx);
}

#[gpui::test]
fn the_keyboard_reaches_and_opens_the_first_item(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    // Tab goes to the first app, and Enter starts it.
    cx.simulate_keystrokes("tab enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    assert!(matches!(&commands.borrow()[..], [Command::StartApp(id)] if id == "App.One"));
    // Shift+F10 opens its menu, whose last line is "Never suggest this app".
    cx.simulate_keystrokes("shift-f10");
    cx.simulate_keystrokes("up enter");
    view.update(cx, |view, _| {
        view.stop();
        assert!(view.apps.is_empty());
        assert_eq!(view.hidden[0].0, Never::App("App.One".into()));
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn what_is_hidden_leaves_at_once_and_undo_takes_the_rule_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let engine = cx.update(|_, cx| Backend::engine(cx).home);
    let rules = [
        (Never::Item(r"C:\work\plan.docx".into()), vec!["notes.txt", "bill.pdf"], vec!["work", "deep"]),
        (Never::Folder(r"C:\private".into()), vec!["plan.docx", "bill.pdf"], vec!["work"]),
        (Never::FileType("pdf".into()), vec!["plan.docx", "notes.txt"], vec!["work", "deep"]),
    ];
    for (rule, files, folders) in rules {
        show(&view, page(), cx);
        view.update(cx, |view, cx| {
            view.never_suggest(rule.clone(), "it".into(), cx);
            // Still in the same step: no frame can be drawn before this.
            assert_eq!((names(&view.files), names(&view.folders)), (files, folders));
            assert_eq!(view.hidden.len(), 1);
            view.stop();
        });
        assert_eq!(engine.never_rules(), std::slice::from_ref(&rule));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.message.as_ref().unwrap().undo == Some(rule.clone())));
        view.update(cx, |view, cx| {
            view.suggest_again(&rule, cx);
            view.stop();
            assert!(view.message.is_none() && view.hidden.is_empty());
        });
        assert_eq!(engine.never_rules(), []);
    }
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_hidden_file_stays_away_when_the_page_is_ranked_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let file = folder.0.join("a.txt");
    fs::write(&file, "test").unwrap();
    let (view, _, cx) = home(&folder, cx);
    cx.update(|_, cx| Backend::engine(cx).home.opened(&file, false));
    let shows =
        |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.files.iter().any(|item| item.path == file));
    wait(cx, |cx| {
        view.update(cx, |view, cx| view.refresh(cx));
        wait(cx, |cx| view.read_with(cx, |view, _| view.opening.is_none()));
        shows(cx)
    });
    view.update(cx, |view, cx| {
        view.never_suggest(Never::Item(file.clone()), "it".into(), cx);
        view.is_complete = false;
    });
    wait(cx, |cx| {
        assert!(!shows(cx));
        view.read_with(cx, |view, _| view.is_complete)
    });
    assert!(!shows(cx));
    close(&view, &folder, cx);
}

#[gpui::test]
fn the_first_day_shows_a_hint_and_only_when_it_is_sure(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, Page::default(), cx);
    assert!(cx.debug_bounds("home-notice").is_none());
    show(&view, Page { is_complete: true, ..Page::default() }, cx);
    assert!(cx.debug_bounds("home-notice").is_some());
    // Coming back to Home ranks again. The hint must not blink meanwhile.
    show(&view, Page::default(), cx);
    assert!(cx.debug_bounds("home-notice").is_some());
    show(&view, page(), cx);
    assert!(cx.debug_bounds("home-notice").is_none());
    close(&view, &folder, cx);
}

#[gpui::test]
fn unreadable_choices_show_an_error_and_no_suggestion(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| view.show_page(HomeEvent::Failed("damaged"), cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-notice").is_some());
    view.read_with(cx, |view, _| assert!(view.files.is_empty() && view.apps.is_empty() && view.is_unreadable));
    close(&view, &folder, cx);
}

#[gpui::test]
fn dragging_a_pin_changes_its_place(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let engine = cx.update(|_, cx| Backend::engine(cx).home);
    let paths = ["one", "two", "three"].map(|name| folder.0.join(name));
    for path in &paths {
        fs::create_dir(path).unwrap();
        assert_eq!(engine.pin(path).unwrap().next_blocking(), None);
    }
    view.update(cx, |view, cx| {
        view.show_pins(engine.pins(), cx);
        view.stop();
    });
    cx.run_until_parked();
    let middle = |cx: &mut VisualTestContext, row| cx.debug_bounds(row).unwrap().center();
    let (from, to) = (middle(cx, "home-pin-row-0"), middle(cx, "home-pin-row-2"));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(0.), px(12.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    let order: Vec<_> = engine.pins().into_iter().map(|pin| pin.path).collect();
    assert_eq!(order, [paths[1].clone(), paths[2].clone(), paths[0].clone()]);
    close(&view, &folder, cx);
}

#[gpui::test]
fn an_offline_pin_stays_and_a_pinned_item_is_not_suggested_twice(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| {
        view.show_pins(vec![pin(r"C:\work", PinState::Ready), pin(r"\\nas\files", PinState::Offline)], cx);
        view.stop();
        assert_eq!(names(&view.folders), ["deep"]);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-pin-row-1").is_some());
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_drive_that_answers_later_does_not_move_the_page(cx: &mut TestAppContext) {
    use backend_engine::home::DriveKind;
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let drive = |letter: &str, state| Drive { root: letter.into(), kind: DriveKind::Network, state };
    let unknown = |letter: &str| Drive { kind: DriveKind::Unknown, ..drive(letter, DriveState::Waiting) };
    let bounds = |cx: &mut VisualTestContext| cx.debug_bounds("home-drive-1").unwrap();
    view.update(cx, |view, cx| {
        // The kind is known a moment later, long before a slow drive answers.
        view.show_drive(unknown(r"Z:\"), cx);
        view.show_drive(drive(r"Z:\", DriveState::Waiting), cx);
        view.show_drive(drive(r"Y:\", DriveState::Waiting), cx);
    });
    cx.run_until_parked();
    let before = bounds(cx);
    view.update(cx, |view, cx| view.show_drive(drive(r"Y:\", DriveState::NotAnswering), cx));
    cx.run_until_parked();
    assert_eq!(bounds(cx), before);
    view.update(cx, |view, cx| {
        // Asking again keeps the last answer on screen.
        view.show_drive(drive(r"Y:\", DriveState::Waiting), cx);
        let rows: Vec<_> = view.drives.iter().map(|row| (row.name.as_ref(), row.space.as_ref())).collect();
        assert_eq!(rows, [("Network drive (Y:)", "Not answering"), ("Network drive (Z:)", "Checking…")]);
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_narrow_pane_puts_the_side_column_below(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| {
        view.show_pins(vec![pin(r"C:\pinned", PinState::Ready)], cx);
        view.stop();
    });
    for (width, is_below) in [(1200., false), (560., true), (360., true)] {
        cx.simulate_resize(gpui::size(px(width), px(900.)));
        cx.run_until_parked();
        let (pin, file) = (cx.debug_bounds("home-pin-row-0").unwrap(), cx.debug_bounds("home-file-row-2").unwrap());
        assert_eq!(pin.top() > file.bottom(), is_below, "{width}");
        // Beside the files the side column keeps the width of the design.
        assert!(is_below || pin.size.width < px(320.), "{:?}", pin.size.width);
        assert!(pin.right() <= px(width) && file.right() <= px(width));
    }
    close(&view, &folder, cx);
}

#[test]
fn every_text_used_here_is_in_the_language_file() {
    let source = [
        include_str!("mod.rs"),
        include_str!("choices.rs"),
        include_str!("draw.rs"),
        include_str!("menu.rs"),
        include_str!("message.rs"),
        include_str!("pins.rs"),
        include_str!("words.rs"),
    ]
    .concat();
    let keys: Vec<&'static str> =
        source.split('"').filter(|text| text.starts_with("home.")).map(|key| &*key.to_owned().leak()).collect();
    assert!(keys.len() > 50);
    for key in keys {
        assert_ne!(t(key), key, "{key} has no text");
    }
}
