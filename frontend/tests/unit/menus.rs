//! The menu in a window without a screen.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    actions::ActionId,
    items::PathStyle,
    logs::{Job, events::MENU_OPEN},
};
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
struct Temp(crate::free_folder::FreeFolder);

impl Temp {
    fn new() -> Self {
        let folder = crate::free_folder::free_folder("explorer-menus");
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, "text").unwrap();
        file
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

pub(super) struct Test<'a> {
    pub cx: &'a mut VisualTestContext,
    host: Entity<Host>,
    list: FocusHandle,
    pub asked: Asked,
    folder: Temp,
}

impl<'a> Test<'a> {
    pub fn new(cx: &'a mut TestAppContext) -> Self {
        let folder = Temp::new();
        // The answers come from real threads.
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            theme::apply(
                &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
                cx,
            );
            Backend::install(Engine::new(&folder.0), cx);
        });
        let (host, cx) = cx.add_window_view(|_, cx| Host { list: cx.focus_handle(), pressed: None });
        let list = host.read_with(cx, |host, _| host.list.clone());
        cx.update(|window, cx| list.focus(window, cx));
        cx.run_until_parked();
        Self { cx, host, list, asked: Asked::default(), folder }
    }

    pub fn show(&mut self, items: Vec<PathBuf>, now: Situation, at: Point<Pixels>) {
        let request = self.request(items, now, at);
        self.cx.update(|window, cx| show(request, window, cx));
        self.cx.run_until_parked();
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.file(name)
    }

    fn request(&self, items: Vec<PathBuf>, now: Situation, position: Point<Pixels>) -> Request {
        let place = Place::Folder(self.folder.0.clone());
        Request {
            items: items.into(),
            is_folder: false,
            place,
            now,
            shown: Shown::default(),
            position,
            run: self.run(),
        }
    }

    fn open(&mut self, menu: Menu, at: Point<Pixels>) {
        let run = self.run();
        self.cx.update(|window, cx| open(menu, at, run, window, cx));
        self.cx.run_until_parked();
    }

    fn run(&self) -> Run {
        let asked = self.asked.clone();
        Rc::new(move |command, _, _| asked.borrow_mut().push(command))
    }

    pub fn sees(&mut self, label: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(label)
    }

    /// Waits for a thread of the engine. The clock of the window stands still meanwhile.
    pub fn wait(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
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
    // New folder, New file, then past Paste and Undo to Sort, View and Show hidden files.
    test.cx.simulate_keystrokes("down down down down down enter");
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::ShowHidden)]));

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

fn is_inside(row: Bounds<Pixels>, width: f32, height: f32) -> bool {
    row.left() >= px(0.) && row.right() <= px(width) && row.top() >= px(0.) && row.bottom() <= px(height)
}

#[gpui::test]
fn the_menu_stays_inside_the_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    for (width, height) in [(900., 900.), (420., 200.)] {
        test.cx.simulate_resize(size(px(width), px(height)));
        for at in [point(px(width - 2.), px(height - 2.)), point(px(1.), px(1.))] {
            test.show(Vec::new(), folder_with(0), at);
            let first = test.sees("menus.new_folder").unwrap();
            assert!(is_inside(first, width, height), "{first:?} {width} {at:?}");
            if height > 600. {
                assert!(is_inside(test.sees("menus.others").unwrap(), width, height));
            }
            test.cx.simulate_keystrokes("escape");
        }
    }
}

/// A file with everything that Windows may offer for one, so that the menu is as long as it gets.
fn show_long(test: &mut Test, at: Point<Pixels>) {
    let item = PathBuf::from(r"C:\no-such-7f3a\photo.jpg");
    let now = Situation { in_cloud: true, ..folder_with(1) };
    let request = test.request(vec![item.clone()], now, at);
    let offers = Running::start("test", |events, _| {
        let verbs = vec![Verb::Edit, Verb::Print, Verb::SetAsWallpaper];
        events.send(Offer::Kind { folder: false, verbs });
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| {
            layer.show_one(request, item, offers, Job::start(MENU_OPEN), window, cx)
        });
    });
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
}

#[gpui::test]
fn both_menus_fit_near_every_edge(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let (width, height) = (1000., 700.);
    test.cx.simulate_resize(size(px(width), px(height)));
    for at in [(2., 2.), (998., 2.), (2., 698.), (998., 698.), (500., 350.)] {
        for (row, last) in [("menus.more", "menus.edit"), ("menus.others", "menus.other")] {
            show_long(&mut test, point(px(at.0), px(at.1)));
            for label in ["menus.cut", "menus.open", "menus.more", "menus.others"] {
                let row = test.sees(label).unwrap();
                assert!(is_inside(row, width, height), "{label} {row:?} at {at:?}");
            }
            // Other programs have much to add, and one of them does not answer.
            test.cx.update(|window, cx| {
                layer::with(window, cx, |layer, _, cx| {
                    layer.others.clear();
                    layer.plain.levels.others = Some(vec![Row::new("app", "menus.other", Choice::Nothing); 30]);
                    layer.plain.is_waiting = true;
                    layer.refresh(cx);
                });
            });
            let row = test.sees(row).unwrap();
            test.cx.simulate_click(row.center(), Modifiers::default());
            test.cx.run_until_parked();
            // Its last row is there, or can be scrolled to.
            test.cx.simulate_keystrokes("right end");
            test.cx.run_until_parked();
            let seen = test.sees(last).unwrap_or_else(|| panic!("{last} at {at:?}"));
            assert!(is_inside(seen, width, height), "{last} {seen:?} at {at:?}");
            assert!(seen.left() >= row.right() || seen.right() <= row.left(), "{seen:?} is beside {row:?}");
            test.cx.simulate_keystrokes("escape escape");
        }
    }
}

#[gpui::test]
fn letters_lead_to_the_rows_that_start_with_them(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    // Show hidden files, past Sort and group. Paste is grey, so P is only for Properties.
    test.cx.simulate_keystrokes("s s enter");
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::ShowHidden)]));
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    // Into More, and there to the first row with this letter.
    test.cx.simulate_keystrokes("m right r enter");
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [_, Command::Action(ActionId::FolderRules)]), "{:?}", test.asked);
}

#[gpui::test]
fn a_slow_answer_does_not_hold_the_menu_or_move_its_rows(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let item = PathBuf::from(r"C:\no-such-7f3a\notes.txt");
    let request = test.request(vec![item.clone()], folder_with(1), point(px(40.), px(40.)));
    // Windows answers only when the test says so.
    let (answer, answers) = mpsc::channel();
    let offers = Running::start("test", move |events, _| {
        while let Ok(offer) = answers.recv() {
            events.send(offer);
        }
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| {
            layer.show_one(request, item, offers, Job::start(MENU_OPEN), window, cx)
        });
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
    let app = OtherApp { name: "Notes".into(), id: "none".into(), icon: None };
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
    test.wait("the menu opens", |test| test.sees("menus.more").is_some());
    let more = test.sees("menus.more").unwrap();
    test.cx.simulate_click(more.center(), Modifiers::default());
    test.cx.run_until_parked();
    let row = test.sees("menus.show_in_explorer").unwrap();
    test.cx.simulate_click(row.center(), Modifiers::default());
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.not_found")]));
}

#[gpui::test]
fn a_newer_menu_takes_the_place_of_one_that_still_looks(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.file("notes.txt");
    let request = test.request(vec![file], folder_with(1), point(px(40.), px(40.)));
    let (pins, run) = (pin_menu(&r"C:\a".into(), 0, 1, Rc::new(|_, _, _| {}), new_menu()), test.run());
    test.cx.update(|window, cx| {
        show(request, window, cx);
        open(pins, point(px(60.), px(60.)), run, window, cx);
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
    println!("TIME {time:?}");
    assert!(time < Duration::from_millis(50), "{time:?}");
}

#[gpui::test]
fn a_right_click_beside_an_open_menu_opens_the_next_one(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.file("notes.txt");
    let (place, run) = (Place::Folder(test.folder.0.clone()), test.run());
    let pressed: Pressed = Rc::new(move |at, window, cx| {
        let (items, place, run) = (vec![file.clone()], place.clone(), run.clone());
        let now = folder_with(1);
        show(
            Request { items: items.into(), is_folder: false, place, now, shown: Shown::default(), position: at, run },
            window,
            cx,
        );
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
    let place = Place::Folder(r"C:\no-such-7f3a".into());
    test.open(items::levels(&item, &place, &folder_with(1), &Shown::default(), None).first, Point::default());
    let row = test.sees("menus.open_with").unwrap();
    test.cx.simulate_click(row.center(), Modifiers::default());
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.not_found")]));
}

#[gpui::test]
fn every_app_can_be_reached_in_a_low_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(700.), px(200.)));
    let request = test.request(vec![r"C:\no-such-7f3a\notes.txt".into()], folder_with(1), point(px(4.), px(4.)));
    let item = request.items[0].clone();
    let offers = Running::start("test", |events, _| {
        events.send(Offer::Kind { folder: false, verbs: Vec::new() });
        events.send(Offer::Apps(vec![OtherApp { name: "Notes".into(), id: "none".into(), icon: None }; 6]));
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, window, cx| {
            layer.show_one(request, item, offers, Job::start(MENU_OPEN), window, cx)
        });
    });
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
    test.cx.simulate_keystrokes("down down right");
    test.wait("the apps arrive", |test| test.sees("menus.choose_app").is_some());
    test.cx.simulate_keystrokes("up");
    test.cx.run_until_parked();
    let last = test.sees("menus.choose_app").unwrap();
    assert!(last.top() >= px(0.) && last.bottom() <= px(200.), "{last:?}");
}

#[gpui::test]
fn the_sort_menu_opens_beside_and_the_keyboard_goes_there_and_back(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    let sort = test.sees("menus.sort").unwrap();
    // Sort and group, its menu, and there from Name to Changed.
    test.cx.simulate_keystrokes("down down down right down");
    let size = test.sees("menus.sort.size").expect("the menu beside is open");
    assert!(size.left() > sort.right());
    test.cx.simulate_keystrokes("left");
    assert!(test.sees("menus.sort.size").is_none());
    assert!(test.sees("menus.sort").is_some());
    test.cx.simulate_keystrokes("enter down enter");
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::SortByDate)]));
    assert!(test.sees("menus.sort").is_none());
}

#[gpui::test]
fn the_pointer_opens_a_menu_beside_and_may_cross_other_rows_to_it(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    let over = |test: &mut Test, label| {
        let at = test.sees(label).unwrap().center();
        test.cx.simulate_mouse_move(at, None, Modifiers::default());
        test.cx.run_until_parked();
    };
    over(&mut test, "menus.sort");
    assert!(test.sees("menus.sort.date").is_some());
    // Across the next row, quickly.
    over(&mut test, "menus.view");
    over(&mut test, "menus.sort.date");
    test.cx.executor().advance_clock(Duration::from_secs(1));
    test.cx.run_until_parked();
    assert!(test.sees("menus.sort.date").is_some());
    // And now to stay.
    over(&mut test, "menus.view");
    test.cx.executor().advance_clock(Duration::from_secs(1));
    test.cx.run_until_parked();
    assert!(test.sees("menus.sort.date").is_none());
    let icons = test.sees("menus.view.icons").unwrap();
    test.cx.simulate_click(icons.center(), Modifiers::default());
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::ViewIcons)]));
}

#[gpui::test]
fn the_tiles_are_above_the_rows_and_go_sideways(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let two = vec![PathBuf::from(r"C:\no-such-7f3a\a"), PathBuf::from(r"C:\no-such-7f3a\b")];
    test.show(two, folder_with(2), point(px(40.), px(40.)));
    let (cut, delete) = (test.sees("menus.cut").unwrap(), test.sees("menus.delete").unwrap());
    assert_eq!((cut.top(), cut.size), (delete.top(), delete.size));
    assert!(cut.bottom() < test.sees("menus.open").unwrap().top());
    // Up from Open is Cut, then Copy and Rename.
    test.cx.simulate_keystrokes("down up right right right enter");
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::Delete)]));
}

#[gpui::test]
fn copy_path_writes_one_path_in_each_line(cx: &mut TestAppContext) {
    let test = Test::new(cx);
    let two = [PathBuf::from(r"C:\a\b"), PathBuf::from(r"C:\a\c")];
    test.cx.update(|_, cx| copy_paths(&two, cx));
    // The clipboard of the test window, not the real one.
    let text = test.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(text.as_deref(), Some("C:\\a\\b\r\nC:\\a\\c"));
}

#[gpui::test]
fn a_path_is_copied_in_another_way_or_the_user_hears_why_not(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let two = vec![PathBuf::from(r"C:\a\b c"), PathBuf::from(r"C:\a\d")];
    let copy = |test: &mut Test, style| {
        let (two, run) = (two.clone(), test.run());
        test.cx.update(|window, cx| copy_paths_as(two, style, Some(r"C:\x".into()), run, window, cx));
    };
    let text = |test: &mut Test| test.cx.read_from_clipboard().and_then(|item| item.text());
    copy(&mut test, PathStyle::Relative);
    test.wait("the paths", |test| text(test).as_deref() == Some("..\\a\\b c\r\n..\\a\\d"));
    // What is on the clipboard stays when there is nothing better.
    copy(&mut test, PathStyle::Network);
    test.wait("the reason", |test| !test.asked.borrow().is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.problem.no_network_path")]));
    assert!(text(&mut test).is_some_and(|text| text.starts_with("..")));
}

#[gpui::test]
fn a_tab_a_pin_and_a_drop_run_their_own_work(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let heard = Rc::new(RefCell::new(Vec::<String>::new()));
    let say = |heard: &Rc<RefCell<Vec<String>>>, text: String| heard.borrow_mut().push(text);
    let (one, two, three) = (heard.clone(), heard.clone(), heard.clone());
    let menus = [
        (
            tab_menu(false, &Situation::default(), Rc::new(move |id, _, _| say(&one, format!("{id:?}")))),
            "menus.tab.to_window",
        ),
        (
            pin_menu(&r"C:\a".into(), 1, 3, Rc::new(move |to, _, _| say(&two, to.to_string())), new_menu()),
            "menus.move_down",
        ),
        (drop_menu(Rc::new(move |how, _, _| say(&three, format!("{how:?}"))), true, true), "menus.drop.move"),
    ];
    for (menu, row) in menus {
        test.open(menu, point(px(40.), px(40.)));
        let row = test.sees(row).unwrap();
        test.cx.simulate_click(row.center(), Modifiers::default());
        test.cx.run_until_parked();
    }
    assert_eq!(*heard.borrow(), ["MoveTabToWindow", "2", "Move"]);
}

#[gpui::test]
fn a_list_in_more_opens_below_its_row_and_a_long_menu_shows_that_it_goes_on(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(900.), px(600.)));
    let file = vec![PathBuf::from(r"C:\no-such-7f3a\notes.txt")];
    test.show(file, folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.more").is_some());
    let more = test.sees("menus.more").unwrap();
    test.cx.simulate_click(more.center(), Modifiers::default());
    test.cx.run_until_parked();
    let tools = test.sees("menus.tools").expect("the tools are one row");
    assert!(test.sees("menus.checksums").is_none());
    test.cx.simulate_click(tools.center(), Modifiers::default());
    test.cx.run_until_parked();
    assert_eq!(test.sees("menus.tools"), Some(tools), "it stays where it is");
    let inside = test.sees("menus.checksums").expect("the list is open");
    assert!(inside.top() >= tools.bottom());
    // The other lists open too, until there is no room.
    for label in ["menus.copy_path_as", "menus.own"] {
        test.cx.simulate_keystrokes("end");
        test.cx.run_until_parked();
        let row = test.sees(label).unwrap();
        test.cx.simulate_click(row.center(), Modifiers::default());
        test.cx.run_until_parked();
    }
    test.cx.simulate_keystrokes("home");
    assert!(test.sees("chevron-down").is_some(), "there is more below");
    test.cx.simulate_keystrokes("end down up");
    assert!(test.sees("chevron-up").is_some(), "there is more above");
    // The same row closes a list.
    test.cx.simulate_keystrokes("home");
    test.cx.run_until_parked();
    let tools = test.sees("menus.tools").unwrap();
    test.cx.simulate_click(tools.center(), Modifiers::default());
    test.cx.run_until_parked();
    assert!(test.sees("menus.checksums").is_none());
}
