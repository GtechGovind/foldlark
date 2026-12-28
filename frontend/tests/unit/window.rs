//! Tabs and windows. The other test files use the helpers from here.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use backend_core::{
    actions::ActionId,
    navigation::{Place, Tabs},
};
use backend_engine::Engine;
use gpui::{
    AnyWindowHandle, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
};
use gpui_component::WindowExt;
use serde_json::Value;

use super::{MainWindow, going::Step, opening, pane::Pane};
use crate::{
    app::{Backend, Command},
    sharing, transfers,
    ui::theme,
};

/// A folder of its own under the system temp folder, removed at the end.
pub struct Folder(pub PathBuf, TestAppContext);

impl Folder {
    fn new(cx: &TestAppContext) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // Windows gives process ids again, so an earlier test program can have left one with this name.
        loop {
            let name = format!("window-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let path = std::env::temp_dir().join(name);
            match std::fs::create_dir(&path) {
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                made => break made.map(|()| Self(path, cx.clone())).unwrap(),
            }
        }
    }

    pub fn make(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // The app holds the database, so it must go first.
        self.1.update(|cx| {
            for window in cx.windows() {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        });
        self.1.run_until_parked();
        // File work goes on without its window, and needs the app until it ends.
        for _ in 0..400 {
            if !self.1.update(|cx| transfers::window_closed(false, cx)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            self.1.run_until_parked();
        }
        self.1.update(|cx| {
            sharing::stop(cx);
            drop(cx.remove_global::<Backend>());
        });
        self.1.run_until_parked();
        // A late worker may still hold the database, or make it again, so the folder must stay away for a while.
        let mut gone = 0;
        for _ in 0..400 {
            let _ = std::fs::remove_dir_all(&self.0);
            gone = if self.0.exists() { 0 } else { gone + 1 };
            if gone == 6 {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// An app with one window at `place`. Its data is in the folder "data" of the test's own folder.
pub fn start(
    cx: &mut TestAppContext,
    place: impl FnOnce(&Folder) -> Place,
) -> (Folder, Entity<MainWindow>, &mut VisualTestContext) {
    let folder = Folder::new(cx);
    cx.executor().allow_parking();
    let place = place(&folder);
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(
            &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
            cx,
        );
        Backend::install(Engine::new(&folder.make("data")), cx);
        opening::open_tabs(Tabs::new(place), None, None, cx);
    });
    cx.run_until_parked();
    let (window, view) = windows(cx).remove(0);
    (folder, view, VisualTestContext::from_window(window, cx).into_mut())
}

/// All windows, the one used last first.
pub fn windows(cx: &TestAppContext) -> Vec<(AnyWindowHandle, Entity<MainWindow>)> {
    let windows = cx.read(opening::windows);
    windows.into_iter().filter_map(|(window, view)| Some((window, view.upgrade()?))).collect()
}

/// Waits for the engine, which works on real threads.
#[track_caller]
pub fn until(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "it never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Folders of the active tabs' active pane.
pub fn place(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Place {
    view.read_with(cx, |view, _| view.active_panes().unwrap().active().current().place.clone())
}

/// What is selected in the active pane. Nothing while no folder is shown there.
pub fn selected(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    let folder = view.read_with(cx, |view, _| view.active_pane().and_then(Pane::shown_folder).cloned());
    folder.map(|folder| folder.read_with(cx, |folder, _| folder.selected())).unwrap_or_default()
}

pub fn messages(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.notifications(cx).len())
}

pub fn run(view: &Entity<MainWindow>, command: Command, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.run(command, window, cx)));
    cx.run_until_parked();
}

pub fn go(view: &Entity<MainWindow>, folder: &Path, cx: &mut VisualTestContext) {
    let place = Place::Folder(folder.to_owned());
    cx.update(|window, cx| view.update(cx, |view, cx| view.go_to(Step::To(place), window, cx)));
    cx.run_until_parked();
}

fn tab_count(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |view, _| view.tabs.all().len())
}

/// Position of the active tab.
fn active(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |view, _| {
        let id = view.tabs.active().unwrap().id();
        view.tabs.all().iter().position(|tab| tab.id() == id).unwrap()
    })
}

/// What a screen reader is told: every element with its role and name.
pub fn spoken(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    let tree: Value = serde_json::from_str(&json).unwrap();
    tree["nodes"].as_object().unwrap().values().map(|node| node["aria"].clone()).collect()
}

/// Fails when a control on the screen has no name or role. Gives the number of controls.
pub fn all_named(cx: &mut VisualTestContext, screen: &str) -> u64 {
    let mut checked = 0;
    for node in spoken(cx) {
        let role = node["role"].as_str().unwrap();
        // Only a title of the library itself names this one. Ours is on the group right inside, which is checked where
        // dialogs are.
        if role == "Dialog" {
            continue;
        }
        let is_control = !node["on_action"].is_null()
            || matches!(role, "Button" | "CheckBox" | "Switch" | "Slider" | "Tab" | "TextInput" | "MenuItem");
        let name = node["label"].as_str().unwrap_or_default();
        assert!(!is_control || (!name.trim().is_empty() && role != "GenericContainer"), "{screen}: {node}");
        // A key of the texts, such as "window.home", means that its text is missing.
        let is_key =
            ["window.", "settings.", "menus.", "files.", "action."].iter().any(|start| name.starts_with(start));
        assert!(!is_key, "{screen}: {name} has no text");
        checked += u64::from(is_control);
    }
    checked
}

#[gpui::test]
fn tabs_open_close_duplicate_pin_and_move_by_key(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_keystrokes("ctrl-t ctrl-t");
    assert_eq!((tab_count(&view, cx), active(&view, cx)), (3, 2));
    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(active(&view, cx), 0);
    cx.simulate_keystrokes("ctrl-shift-tab ctrl-shift-pageup");
    assert_eq!(active(&view, cx), 1);
    go(&view, &folder.make("one"), cx);
    run(&view, Command::Action(ActionId::DuplicateTab), cx);
    assert_eq!((tab_count(&view, cx), active(&view, cx)), (4, 2));
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one")));
    run(&view, Command::Action(ActionId::PinTab), cx);
    assert_eq!(active(&view, cx), 0);
    cx.simulate_keystrokes("ctrl-w");
    assert_eq!(tab_count(&view, cx), 3);
    // What the closed tab showed is gone, and with it everything it still loaded.
    let kept = view.read_with(cx, |view, _| view.panes.len());
    assert_eq!(kept, 3);
}

#[gpui::test]
fn each_tab_keeps_its_own_history_and_a_new_background_tab_loads_nothing(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (one, two) = (folder.make("one"), folder.make("two"));
    go(&view, &one, cx);
    run(&view, Command::GoInNewTab(Place::Folder(two.clone())), cx);
    assert_eq!((tab_count(&view, cx), active(&view, cx)), (2, 0));
    assert_eq!(view.read_with(cx, |view, _| view.panes.len()), 1);
    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(place(&view, cx), Place::Folder(two.clone()));
    // This tab has nowhere to go back to.
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Folder(two));
    cx.simulate_keystrokes("ctrl-tab alt-left");
    assert_eq!(place(&view, cx), Place::Home);
}

#[gpui::test]
fn fifty_tabs_switch_fast(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    for number in 0..49 {
        run(&view, Command::GoInNewTab(Place::Folder(folder.make(&number.to_string()))), cx);
    }
    let steps = 20;
    for _ in 0..steps {
        cx.simulate_keystrokes("ctrl-tab");
    }
    let start = Instant::now();
    for _ in 0..steps {
        cx.simulate_keystrokes("ctrl-shift-tab");
    }
    let each = start.elapsed() / steps;
    println!("a switch takes {each:?} in this build");
    // The goal is 16 ms in the finished program. A test build is several times slower.
    assert!(each < Duration::from_millis(100), "{each:?}");
}

#[gpui::test]
fn a_tab_moves_into_its_own_window_and_back(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    // The only tab has its own window already.
    run(&view, Command::Action(ActionId::MoveTabToWindow), cx);
    assert_eq!(cx.windows().len(), 1);
    cx.simulate_keystrokes("ctrl-t");
    go(&view, &folder.make("one"), cx);
    run(&view, Command::Action(ActionId::MoveTabToWindow), cx);
    assert_eq!((cx.windows().len(), tab_count(&view, cx)), (2, 1));
    let own = cx.update(|window, _| window.window_handle());
    let (other, moved) = windows(cx).into_iter().find(|(window, _)| *window != own).unwrap();
    assert_eq!(place(&moved, cx), Place::Folder(folder.0.join("one")));
    // Back to the first window, as when it is dropped there.
    let tab = other
        .update(cx, |_, window, cx| {
            moved.update(cx, |moved, cx| {
                let id = moved.tabs.active().unwrap().id();
                moved.take_tab(id, window, cx).unwrap()
            })
        })
        .unwrap();
    cx.update(|window, cx| view.update(cx, |view, cx| view.adopt(tab, window, cx)));
    cx.run_until_parked();
    assert_eq!((cx.windows().len(), tab_count(&view, cx), active(&view, cx)), (1, 2, 1));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Home);
}

/// The middle of a tab, a little to the left so that it is not the close button.
fn tab(name: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    let bounds = cx.debug_bounds(name).unwrap();
    point(bounds.origin.x + px(14.), bounds.center().y)
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for part in [0.2, 0.6, 1.] {
        cx.simulate_mouse_move(from + (to - from) * part, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_mouse_chooses_closes_and_reorders_tabs(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_keystrokes("ctrl-t ctrl-t");
    go(&view, &folder.make("last"), cx);
    let first = tab("tab-0", cx);
    cx.simulate_click(first, Modifiers::default());
    assert_eq!(active(&view, cx), 0);
    let last = tab("tab-2", cx);
    drag(last, first, cx);
    cx.simulate_click(first, Modifiers::default());
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("last")));
    // Into the empty part of the title bar: to the end.
    drag(first, point(px(600.), px(20.)), cx);
    let first_place = view.read_with(cx, |view, _| view.tabs.all()[2].panes.active().current().place.clone());
    assert_eq!(first_place, Place::Folder(folder.0.join("last")));
    let middle = tab("tab-1", cx);
    cx.simulate_mouse_down(middle, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Middle, Modifiers::default());
    assert_eq!((tab_count(&view, cx), cx.windows().len()), (2, 1));
}

#[gpui::test]
fn the_active_tab_is_whole_also_with_a_longer_name(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(gpui::size(px(900.), px(600.)));
    cx.simulate_keystrokes("ctrl-t ctrl-t ctrl-t ctrl-t");
    go(&view, &folder.make("a name that needs far more room"), cx);
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (tab, strip) = (cx.debug_bounds("tab-4").unwrap(), cx.debug_bounds("tabs").unwrap());
    assert!(tab.right() <= strip.right() + px(0.5), "{tab:?} {strip:?}");
}

#[gpui::test]
fn a_tab_dropped_outside_gets_a_window_or_joins_the_one_there(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_keystrokes("ctrl-t ctrl-t");
    go(&view, &folder.make("one"), cx);
    let size = cx.update(|window, _| window.bounds().size);
    let from = tab("tab-2", cx);
    let far = point(size.width + px(3000.), px(100.));
    drag(from, far, cx);
    assert_eq!((cx.windows().len(), tab_count(&view, cx)), (2, 2));
    let own = cx.update(|window, _| window.window_handle());
    let (window, other) = windows(cx).into_iter().find(|(window, _)| *window != own).unwrap();
    let corner = window.update(cx, |_, window, _| window.bounds().origin).unwrap();
    assert_eq!(corner, cx.update(|window, _| window.bounds().origin) + far);
    // The second one lands on the window that is there now.
    let from = tab("tab-1", cx);
    drag(from, far + point(px(50.), px(50.)), cx);
    assert_eq!((cx.windows().len(), tab_count(&view, cx), tab_count(&other, cx)), (2, 1, 2));
}
