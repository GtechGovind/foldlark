//! The menu in a window without a screen.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{actions::ActionId, settings::Theme};
use backend_engine::{
    Engine, Running,
    shell::{App as OtherApp, Offer, Verb},
};
use gpui::{
    Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement,
    Render, Styled, TestAppContext, VisualTestContext, div, point, px, size,
};

use super::*;
use crate::{
    app::{Backend, Command},
    ui::theme,
};

/// A folder of its own for one test, removed afterwards.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("explorer-menus-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, "text").unwrap();
        file
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A window with only the layer, and a list that has the keyboard.
struct Host {
    list: FocusHandle,
    /// What a right-click on the list opens a menu for.
    pressed: Option<Pressed>,
}

type Pressed = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pressed = self.pressed.clone();
        div()
            .size_full()
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                if let Some(pressed) = &pressed {
                    pressed(event.position, window, cx);
                }
            })
            .child(div().track_focus(&self.list).size_10())
            .child(layer(window, cx))
    }
}

type Asked = Rc<RefCell<Vec<Command>>>;

struct Test<'a> {
    cx: &'a mut VisualTestContext,
    host: Entity<Host>,
    list: FocusHandle,
    asked: Asked,
    folder: Temp,
}

impl<'a> Test<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        let folder = Temp::new();
        // The answers come from real threads.
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            theme::apply(Theme::Dark, cx);
            Backend::install(Engine::new(&folder.0), cx);
        });
        let (host, cx) = cx.add_window_view(|_, cx| Host { list: cx.focus_handle(), pressed: None });
        let list = host.read_with(cx, |host, _| host.list.clone());
        cx.update(|window, cx| list.focus(window, cx));
        cx.run_until_parked();
        Self { cx, host, list, asked: Asked::default(), folder }
    }

    fn show(&mut self, items: Vec<PathBuf>, now: Situation, at: Point<Pixels>) {
        let place = Place::Folder(self.folder.0.clone());
        let run = self.run();
        self.cx.update(|window, cx| show(items, &place, now, at, run, window, cx));
        self.cx.run_until_parked();
    }

    fn run(&self) -> Run {
        let asked = self.asked.clone();
        Rc::new(move |command, _, _| asked.borrow_mut().push(command))
    }

    fn sees(&mut self, label: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(label)
    }

    /// Waits for a thread of the engine. The clock of the window stands still meanwhile.
    fn wait(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < limit, "{what}");
            thread::sleep(Duration::from_millis(2));
            self.cx.run_until_parked();
        }
    }
}

pub(super) fn folder_with(selected: usize) -> Situation {
    Situation { selected, in_folder: true, ..Situation::default() }
}

#[gpui::test]
fn a_menu_for_a_file_opens_and_runs_the_chosen_row(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.file("notes.txt");
    test.show(vec![file], folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
    assert!(test.sees("menus.open_in_new_tab").is_none());
    let copy = test.sees("menus.copy").unwrap();
    assert!(copy.size.height >= px(28.));
    test.cx.simulate_click(copy.center(), Modifiers::default());
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::Copy)]));
    assert!(test.sees("menus.copy").is_none());
    let list = test.list.clone();
    assert!(test.cx.update(|window, _| list.is_focused(window)));
}

#[gpui::test]
fn a_folder_opens_in_a_tab_and_not_with_an_app(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let inner = test.folder.0.join("inner");
    fs::create_dir(&inner).unwrap();
    test.show(vec![inner], folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
    assert!(test.sees("menus.open_in_new_tab").is_some());
    assert!(test.sees("menus.pin").is_some());
}

#[gpui::test]
fn the_keyboard_skips_blocked_rows_and_escape_gives_focus_back(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    // New folder, New file, then past Paste and Undo to Select all.
    test.cx.simulate_keystrokes("down down down enter");
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::SelectAll)]));

    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    assert!(test.sees("menus.paste").is_some());
    test.cx.simulate_keystrokes("escape");
    assert!(test.sees("menus.paste").is_none());
    let list = test.list.clone();
    assert!(test.cx.update(|window, _| list.is_focused(window)));
    assert_eq!(test.asked.borrow().len(), 1);
}

#[gpui::test]
fn a_blocked_row_does_nothing(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    let paste = test.sees("menus.paste").unwrap();
    test.cx.simulate_click(paste.center(), Modifiers::default());
    test.cx.run_until_parked();
    assert!(test.asked.borrow().is_empty());
}

#[gpui::test]
fn the_menu_stays_inside_the_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    for (width, height) in [(900., 700.), (420., 200.)] {
        test.cx.simulate_resize(size(px(width), px(height)));
        for at in [point(px(width - 2.), px(height - 2.)), point(px(1.), px(1.))] {
            test.show(Vec::new(), folder_with(0), at);
            let first = test.sees("menus.new_folder").unwrap();
            assert!(first.left() >= px(0.) && first.right() <= px(width), "{first:?}");
            assert!(first.top() >= px(0.) && first.bottom() <= px(height), "{first:?} {width} {at:?}");
            if height > 600. {
                assert!(test.sees("menus.show_in_explorer").unwrap().bottom() <= px(height));
            }
            test.cx.simulate_keystrokes("escape");
        }
    }
}

#[gpui::test]
fn a_slow_answer_does_not_hold_the_menu_or_move_its_rows(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let item = PathBuf::from(r"C:\no-such-7f3a\notes.txt");
    let request = layer::Request {
        items: vec![item.clone()],
        place: Place::Folder(test.folder.0.clone()),
        now: folder_with(1),
        position: point(px(40.), px(40.)),
        run: test.run(),
    };
    // Windows answers only when the test says so.
    let (answer, answers) = mpsc::channel();
    let offers = Running::start("test", move |events, _| {
        while let Ok(offer) = answers.recv() {
            events.send(offer);
        }
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| layer.show_one(request, item, offers, window, cx));
    });
    test.cx.run_until_parked();
    assert!(test.sees("menus.delete").is_none());
    test.cx.executor().advance_clock(Duration::from_millis(30));
    test.cx.run_until_parked();
    let delete = test.sees("menus.delete").expect("the menu is open");

    // Open, then "Open with", and into its list.
    test.cx.simulate_keystrokes("down down right");
    assert!(test.sees("menus.looking_for_apps").is_some());
    answer.send(Offer::Kind { folder: false, verbs: vec![Verb::Print] }).unwrap();
    let app = OtherApp { name: "Notes".into(), id: "none".into() };
    answer.send(Offer::Apps(vec![app])).unwrap();
    test.wait("the apps arrive", |test| test.sees("menus.choose_app").is_some());
    assert!(test.sees("menus.looking_for_apps").is_none());
    assert!(test.sees("menus.verb.print").is_some());
    assert_eq!(test.sees("menus.delete"), Some(delete));

    // The first app of the list. The file is missing, so nothing is started.
    test.cx.simulate_keystrokes("down enter");
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.not_found")]));
    assert!(test.sees("menus.delete").is_none());
}

#[gpui::test]
fn a_problem_is_told_in_plain_words(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    // A missing file is refused before Windows hears of it, so nothing is started.
    let missing = test.folder.0.join("gone.txt");
    test.show(vec![missing], folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.show_in_explorer").is_some());
    let row = test.sees("menus.show_in_explorer").unwrap();
    test.cx.simulate_click(row.center(), Modifiers::default());
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.not_found")]));
}

#[gpui::test]
fn a_newer_menu_takes_the_place_of_one_that_still_looks(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.file("notes.txt");
    let place = Place::Folder(test.folder.0.clone());
    let run = test.run();
    test.cx.update(|window, cx| {
        show(vec![file], &place, folder_with(1), point(px(40.), px(40.)), run.clone(), window, cx);
        show_pinned(&r"C:\a".into(), point(px(60.), px(60.)), run, window, cx);
    });
    thread::sleep(Duration::from_millis(200));
    test.cx.run_until_parked();
    assert!(test.sees("menus.unpin").is_some());
    assert!(test.sees("menus.delete").is_none());
}

#[gpui::test]
fn the_menu_for_many_files_is_there_within_50_ms(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    // The first menu loads fonts and icons.
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    test.cx.simulate_keystrokes("escape");
    let items: Vec<PathBuf> = (0..100_000).map(|n| format!(r"C:\no-such-7f3a\{n}").into()).collect();
    let start = Instant::now();
    test.show(items, folder_with(100_000), point(px(40.), px(40.)));
    let time = start.elapsed();
    assert!(test.sees("menus.delete").is_some());
    assert!(time < Duration::from_millis(50), "{time:?}");
}

#[gpui::test]
fn a_right_click_beside_an_open_menu_opens_the_next_one(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.file("notes.txt");
    let (place, run) = (Place::Folder(test.folder.0.clone()), test.run());
    let pressed: Pressed = Rc::new(move |at, window, cx| {
        show(vec![file.clone()], &place, folder_with(1), at, run.clone(), window, cx);
    });
    test.host.update(test.cx, |host, cx| {
        host.pressed = Some(pressed);
        cx.notify();
    });
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    assert!(test.sees("menus.new_folder").is_some());
    test.cx.simulate_mouse_down(point(px(600.), px(20.)), MouseButton::Right, Modifiers::default());
    test.cx.run_until_parked();
    test.wait("the next menu opens", |test| test.sees("menus.delete").is_some());
    assert!(test.sees("menus.new_folder").is_none());
    test.cx.simulate_keystrokes("escape");
    let list = test.list.clone();
    assert!(test.cx.update(|window, _| list.is_focused(window)));
}

#[gpui::test]
fn open_with_works_when_windows_could_not_be_asked(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    // The file is missing, so Windows' chooser does not open.
    let item = [PathBuf::from(r"C:\no-such-7f3a\notes.txt")];
    let rows = rows::rows(&item, &Place::Folder(r"C:\no-such-7f3a".into()), &folder_with(1), None);
    let run = test.run();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| layer.open(rows, Point::default(), None, &run, window, cx));
    });
    test.cx.run_until_parked();
    let row = test.sees("menus.open_with").unwrap();
    test.cx.simulate_click(row.center(), Modifiers::default());
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.not_found")]));
}

#[gpui::test]
fn every_app_can_be_reached_in_a_low_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(700.), px(200.)));
    let request = layer::Request {
        items: vec![r"C:\no-such-7f3a\notes.txt".into()],
        place: Place::Folder(test.folder.0.clone()),
        now: folder_with(1),
        position: point(px(4.), px(4.)),
        run: test.run(),
    };
    let item = request.items[0].clone();
    let offers = Running::start("test", |events, _| {
        events.send(Offer::Kind { folder: false, verbs: Vec::new() });
        events.send(Offer::Apps(vec![OtherApp { name: "Notes".into(), id: "none".into() }; 6]));
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| layer.show_one(request, item, offers, window, cx));
    });
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
    test.cx.simulate_keystrokes("down down right");
    test.wait("the apps arrive", |test| test.sees("menus.choose_app").is_some());
    test.cx.simulate_keystrokes("up");
    test.cx.run_until_parked();
    let last = test.sees("menus.choose_app").unwrap();
    assert!(last.top() >= px(0.) && last.bottom() <= px(200.), "{last:?}");
}
