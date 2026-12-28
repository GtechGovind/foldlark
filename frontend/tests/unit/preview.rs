use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Once},
    time::{Duration, Instant},
};

use backend_engine::{Engine, media};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
    prelude::*, px, size,
};
use gpui_component::{Root, scroll::ScrollbarHandle};

use super::{picture::PictureView, text::TextView, *};
use crate::ui::theme;

/// A new folder under the system's temp folder, removed at the end of the test.
pub struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    pub fn new() -> Self {
        let folder = crate::free_folder::free_folder("preview-test");
        Self(folder)
    }

    pub fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

/// A picture of one colour, given as blue, green, red.
fn bmp(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let bytes = row * height;
    let mut file = b"BM".to_vec();
    for number in [54 + bytes, 0, 54, 40, width, height, 1 | 24 << 16, 0, bytes, 0, 0, 0, 0] {
        file.extend(number.to_le_bytes());
    }
    let mut line = color.repeat(width as usize);
    line.resize(row as usize, 0);
    file.extend(line.repeat(height as usize));
    file
}

pub type Commands = Rc<RefCell<Vec<Command>>>;

pub fn open_window<'a>(
    folder: &TestFolder,
    cx: &'a mut TestAppContext,
) -> (Entity<Preview>, Commands, &'a mut VisualTestContext) {
    // The engine works on real threads.
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(
            &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
            cx,
        );
        Backend::install(Engine::new(&folder.0.join("data")), cx);
    });
    let commands = Commands::default();
    let kept = commands.clone();
    let run: Run = Rc::new(move |command, _, _| kept.borrow_mut().push(command));
    let mut preview = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = preview.insert(cx.new(|cx| Preview::new(run, window, cx))).clone();
        Root::new(view, window, cx)
    });
    let preview = preview.unwrap();
    cx.simulate_resize(size(px(1000.), px(800.)));
    (preview, commands, cx)
}

/// Waits for the engine until `ready`.
#[track_caller]
pub fn wait(preview: &Entity<Preview>, cx: &mut VisualTestContext, ready: impl Fn(&Preview, &gpui::App) -> bool) {
    let started = Instant::now();
    loop {
        cx.run_until_parked();
        if preview.read_with(cx, |preview, cx| ready(preview, cx)) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "it never happened");
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub fn show(preview: &Entity<Preview>, path: &Path, cx: &mut VisualTestContext) {
    preview.update_in(cx, |preview, window, cx| preview.show(path.into(), window, cx));
}

/// Puts the program that opens risky files beside the test, where the app looks for it. Everything is silent.
pub fn use_viewer(preview: &Entity<Preview>, cx: &mut VisualTestContext) {
    static COPIED: Once = Once::new();
    const NAME: &str = "foldlark-viewer-host.exe";
    COPIED.call_once(|| {
        let test = std::env::current_exe().unwrap();
        let program = test.ancestors().skip(2).map(|folder| folder.join(NAME)).find(|path| path.exists());
        let program = program.expect("build it first: cargo build -p plugin-viewer-host");
        fs::copy(program, test.with_file_name(NAME)).unwrap();
    });
    preview.update(cx, |preview, _| preview.volume.set(0.));
}

fn picture(preview: &Preview) -> Option<Entity<PictureView>> {
    if let Content::Picture(view) = &preview.shown.as_ref()?.content { Some(view.clone()) } else { None }
}

fn text(preview: &Preview) -> Option<Entity<TextView>> {
    if let Content::Text(view) = &preview.shown.as_ref()?.content { Some(view.clone()) } else { None }
}

pub fn problem(preview: &Preview) -> Option<&'static str> {
    if let Content::Problem(code) = preview.shown.as_ref()?.content { Some(code) } else { None }
}

fn state(preview: &Preview, cx: &gpui::App) -> Option<picture::tests::State> {
    picture(preview)?.read(cx).state()
}

fn visible(preview: &Preview, cx: &gpui::App) -> Vec<(Option<u64>, String)> {
    text(preview).map(|view| view.read(cx).visible()).unwrap_or_default()
}

#[gpui::test]
fn a_picture_zooms_moves_and_rotates(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", bmp(3000, 1500, [9, 20, 200]));
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    // First it has just enough pixels for the panel.
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels.0 > 256));
    let first = preview.read_with(cx, |preview, cx| state(preview, cx).unwrap());
    assert!(first.pixels.0 < 2100 && first.blue == 9 && first.zoom == 1.);

    // Then all of them, because zooming would make it blurry.
    let middle = point(px(500.), px(400.));
    for _ in 0..6 {
        cx.simulate_event(ScrollEvent {
            position: middle,
            delta: ScrollDelta::Lines(point(0., 3.)),
            ..Default::default()
        });
    }
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels == (3000, 1500)));

    let zoom = |cx: &mut VisualTestContext| preview.read_with(cx, |preview, cx| state(preview, cx).unwrap().zoom);
    let before = zoom(cx);
    let modifiers = Modifiers::none();
    cx.simulate_event(gpui::PinchEvent { position: middle, delta: 0.1, modifiers, phase: gpui::TouchPhase::Moved });
    assert!((zoom(cx) - before * 1.1).abs() < 0.01);

    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(middle + point(px(40.), px(0.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    let moved = preview.read_with(cx, |preview, cx| state(preview, cx).unwrap());
    assert!(moved.zoom > 3.5 && moved.moved.x > px(30.), "{moved:?}");
    // Its edge stops at the edge of the panel.
    for _ in 0..200 {
        cx.simulate_keystrokes("shift-left");
    }
    let stopped = preview.read_with(cx, |preview, cx| state(preview, cx).unwrap()).moved.x;
    assert!(stopped > moved.moved.x && stopped < px(3000.));

    cx.simulate_keystrokes("0 r");
    wait(&preview, cx, |preview, cx| {
        state(preview, cx)
            .is_some_and(|state| state.pixels == (1500, 3000) && state.zoom == 1. && state.moved.x == px(0.))
    });
    cx.simulate_keystrokes("r r r");
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels == (3000, 1500)));
}

#[gpui::test]
fn a_larger_window_shows_a_larger_picture(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", bmp(3000, 1500, [9, 20, 200]));
    let (preview, _, cx) = open_window(&folder, cx);
    cx.simulate_resize(size(px(500.), px(400.)));
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels.0 > 256));
    cx.simulate_resize(size(px(1000.), px(800.)));
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels.0 == 3000));
    let width = preview.update_in(cx, |preview, window, cx| {
        let body = panel::body(Kind::Picture, window).size.width;
        (picture(preview).unwrap().read(cx).size(window).width, body)
    });
    assert_eq!(width.0, width.1);
}

#[gpui::test]
fn the_buttons_of_the_window_stay_in_sight(cx: &mut TestAppContext) {
    let (_, _, cx) = open_window(&TestFolder::new(), cx);
    for (width, height) in [(1440., 900.), (1200., 760.), (900., 600.), (640., 480.), (480., 360.)] {
        cx.simulate_resize(size(px(width), px(height)));
        for kind in [Kind::Picture, Kind::Wide, Kind::Text] {
            let frame = cx.update(|window, _| panel::frame(kind, window));
            assert!(frame.top() >= px(crate::window::TOP) && frame.bottom() < px(height), "{height}: {frame:?}");
        }
    }
}

#[gpui::test]
fn all_buttons_fit_in_a_small_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file(&format!("{}.bmp", "long name ".repeat(15)), bmp(300, 200, [9, 20, 200]));
    let (preview, _, cx) = open_window(&folder, cx);
    cx.simulate_resize(size(px(480.), px(360.)));
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| picture(preview).is_some());
    for name in ["preview-previous", "preview-next", "preview-zoom-in", "preview-close"] {
        let button = cx.debug_bounds(name).unwrap();
        assert!(button.left() >= px(12.) && button.right() <= px(468.), "{name} {button:?}");
        assert!(button.size.width >= px(28.) && button.size.height >= px(28.), "{name} {button:?}");
    }
}

#[gpui::test]
fn a_small_picture_keeps_its_size_and_a_drawing_fills_the_panel(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let small = folder.file("a.bmp", bmp(30, 20, [1, 2, 3]));
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#0000ff"/></svg>"##;
    let drawing = folder.file("a.svg", svg);
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &small, cx);
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels == (30, 20)));
    show(&preview, &drawing, cx);
    wait(&preview, cx, |preview, cx| state(preview, cx).is_some_and(|state| state.pixels.0 > 900 && state.blue == 255));

    show(&preview, &folder.file("b.svg", "<svg"), cx);
    wait(&preview, cx, |preview, _| problem(preview) == Some("damaged"));
}

#[gpui::test]
fn text_scrolls_and_jumps_with_the_right_numbers(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let lines: String = (1..=50_000).map(|number| format!("line {number}\n")).collect();
    let path = folder.file("a.txt", lines);
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    let first = |preview: &Preview, cx: &gpui::App| visible(preview, cx).first().and_then(|row| row.0);
    wait(&preview, cx, |preview, cx| first(preview, cx) == Some(1));

    // Through several pages, without ever losing the place.
    let mut expected = 1;
    for _ in 0..100 {
        cx.simulate_keystrokes("pagedown");
        wait(&preview, cx, |preview, cx| !text(preview).unwrap().read(cx).is_reading());
        let rows = preview.read_with(cx, visible);
        for (index, (number, text)) in rows.iter().enumerate() {
            assert_eq!(*text, format!("line {}", number.unwrap()));
            assert_eq!(number.unwrap(), rows[0].0.unwrap() + index as u64);
        }
        let now = rows[0].0.unwrap();
        assert!(now > expected && now <= expected + rows.len() as u64, "{now} after {expected}");
        expected = now;
    }
    cx.simulate_keystrokes("end");
    wait(&preview, cx, |preview, cx| visible(preview, cx).last().is_some_and(|row| row.0 == Some(50_000)));

    // The scroll bar goes anywhere, and the newest place wins.
    let bar = preview.read_with(cx, |preview, cx| text(preview).unwrap().read(cx).bar());
    let height = bar.content_size().height - bar.viewport_bounds().size.height;
    for part in [0.2, 0.9, 0.5] {
        bar.set_offset(point(px(0.), -height * part));
        preview.update(cx, |preview, cx| text(preview).unwrap().update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
    }
    wait(&preview, cx, |preview, cx| first(preview, cx).is_some_and(|line| (24_000..27_000).contains(&line)));
    cx.simulate_keystrokes("home");
    wait(&preview, cx, |preview, cx| first(preview, cx) == Some(1));
}

#[gpui::test]
fn the_last_wish_wins_while_text_is_being_read(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.txt", (1..=50_000).map(|number| format!("line {number}\n")).collect::<String>());
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| text(preview).is_some());
    let view = preview.read_with(cx, |preview, _| text(preview).unwrap());
    let done = |preview: &Preview, cx: &gpui::App| !text(preview).unwrap().read(cx).is_reading();
    let first = |preview: &Preview, cx: &gpui::App| visible(preview, cx)[0].0;

    // Both before the first answer can arrive.
    view.update(cx, |view, cx| {
        view.key("end", cx);
        view.key("home", cx);
    });
    wait(&preview, cx, done);
    assert_eq!(preview.read_with(cx, first), Some(1));

    // Another width while going far away must not lose the place, and cuts the rows again.
    view.update(cx, |view, cx| view.key("end", cx));
    cx.simulate_resize(size(px(500.), px(800.)));
    wait(&preview, cx, done);
    assert_eq!(preview.read_with(cx, |preview, cx| visible(preview, cx).last().unwrap().0), Some(50_000));
    assert!(view.read_with(cx, |view, _| view.is_cut_right()));
}

#[gpui::test]
fn a_narrow_window_wraps_the_text_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.txt", "x".repeat(300));
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, cx| !visible(preview, cx).is_empty());
    let before = preview.read_with(cx, visible).len();
    cx.simulate_resize(size(px(500.), px(800.)));
    wait(&preview, cx, |preview, cx| visible(preview, cx).len() > before);
    assert_eq!(preview.read_with(cx, visible).iter().map(|row| row.1.len()).sum::<usize>(), 300);
}

#[gpui::test]
fn a_new_file_replaces_the_old_one_at_once(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let large = folder.file("large.bmp", bmp(6000, 4000, [1, 2, 3]));
    let path = folder.file("a.txt", "hello");
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &large, cx);
    show(&preview, &path, cx);
    assert!(preview.read_with(cx, |preview, _| picture(preview).is_none()));
    wait(&preview, cx, |preview, cx| visible(preview, cx) == [(Some(1), "hello".into())]);
    // The answer of the older one never arrives.
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(preview.read_with(cx, |preview, _| text(preview).is_some()));
}

#[gpui::test]
fn keys_close_it_and_ask_for_other_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.txt", "hello");
    let (preview, commands, cx) = open_window(&folder, cx);
    let events = Rc::new(RefCell::new(Vec::new()));
    let kept = events.clone();
    cx.update(|_, cx| cx.subscribe(&preview, move |_, event, _| kept.borrow_mut().push(event.clone())).detach());
    for key in ["escape", "space"] {
        show(&preview, &path, cx);
        assert!(preview.read_with(cx, |preview, _| preview.is_open()));
        cx.run_until_parked();
        cx.simulate_keystrokes("right left");
        cx.simulate_keystrokes(key);
        assert!(!preview.read_with(cx, |preview, _| preview.is_open()), "{key}");
    }
    use PreviewEvent::{Next, Previous};
    assert_eq!(*events.borrow(), [Next, Previous, Next, Previous]);
    // The press that opened it may still be held down.
    show(&preview, &path, cx);
    cx.run_until_parked();
    let keystroke = gpui::Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    assert!(preview.read_with(cx, |preview, _| preview.is_open()));
    cx.simulate_keystrokes("space");

    // Escape does nothing once it is closed.
    cx.simulate_keystrokes("escape right");
    assert_eq!(events.borrow().len(), 4);

    show(&preview, &path, cx);
    preview.update_in(cx, |preview, window, cx| preview.open_file(window, cx));
    cx.run_until_parked();
    assert!(matches!(commands.borrow().as_slice(), [Command::Open(paths)] if *paths == [path]));
}

/// A window with something else that has the keyboard.
struct Host {
    list: FocusHandle,
    preview: Entity<Preview>,
}

impl Focusable for Host {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.list.clone()
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(gpui::div().track_focus(&self.list)).child(self.preview.clone())
    }
}

#[gpui::test]
fn the_keyboard_goes_back_to_where_it_was(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.txt", "hello");
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(
            &backend_core::settings::Settings { theme: backend_core::settings::Theme::Light, ..Default::default() },
            cx,
        );
        Backend::install(Engine::new(&folder.0.join("data")), cx);
    });
    let mut host = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let list = cx.focus_handle();
        window.focus(&list, cx);
        let run: Run = Rc::new(|_, _, _| {});
        let made = cx.new(|cx| Host { list, preview: cx.new(|cx| Preview::new(run, window, cx)) });
        Root::new(host.insert(made).clone(), window, cx)
    });
    let host = host.unwrap();
    let preview = host.read_with(cx, |host, _| host.preview.clone());
    // Twice, as when walking through a folder.
    show(&preview, &path, cx);
    show(&preview, &path, cx);
    cx.run_until_parked();
    host.update_in(cx, |host, window, _| assert!(!host.list.is_focused(window)));
    preview.update(cx, |preview, cx| preview.hide(cx));
    cx.run_until_parked();
    host.update_in(cx, |host, window, _| assert!(host.list.is_focused(window)));
}

#[gpui::test]
fn files_that_cannot_be_shown_say_why(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    for (path, code) in [
        (folder.0.join("gone.txt"), "not_found"),
        (folder.file("a.bin", [0, 1, 2, 3, 0, 0, 7]), "no_preview"),
        (folder.file("a.jpg", "no picture"), "damaged"),
    ] {
        show(&preview, &path, cx);
        wait(&preview, cx, |preview, _| problem(preview) == Some(code));
    }

    // Deleted while it is shown. The next page finds out.
    let path = folder.file("a.txt", "a line\n".repeat(5000));
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| text(preview).is_some());
    fs::remove_file(&path).unwrap();
    cx.simulate_keystrokes("end");
    wait(&preview, cx, |preview, _| problem(preview) == Some("not_found"));
}

#[test]
fn every_problem_and_name_has_a_text() {
    let texts: std::collections::HashMap<String, String> =
        serde_json::from_str(include_str!("../../../assets/languages/en-preview.json")).unwrap();
    let code = [
        include_str!("../../src/preview/bytes.rs"),
        include_str!("../../src/preview/closer.rs"),
        include_str!("../../src/preview/folder.rs"),
        include_str!("../../src/preview/mod.rs"),
        include_str!("../../src/preview/content.rs"),
        include_str!("../../src/preview/find.rs"),
        include_str!("../../src/preview/header.rs"),
        include_str!("../../src/preview/model.rs"),
        include_str!("../../src/preview/opening.rs"),
        include_str!("../../src/preview/pages.rs"),
        include_str!("../../src/preview/panel.rs"),
        include_str!("../../src/preview/password.rs"),
        include_str!("../../src/preview/picture.rs"),
        include_str!("../../src/preview/sheet.rs"),
        include_str!("../../src/preview/player.rs"),
        include_str!("../../src/preview/selecting.rs"),
        include_str!("../../src/preview/sizes.rs"),
        include_str!("../../src/preview/table.rs"),
        include_str!("../../src/preview/text.rs"),
        include_str!("../../src/preview/tools.rs"),
        include_str!("../../src/preview/archive.rs"),
        include_str!("../../src/preview/tree.rs"),
        include_str!("../../src/preview/written.rs"),
    ];
    let code = code.concat();
    let used: std::collections::HashSet<_> =
        code.split('"').filter(|part| part.starts_with("preview.") && !part.contains(' ')).collect();
    for key in &used {
        assert!(texts.contains_key(*key), "{key} has no text");
    }
    for key in texts.keys() {
        assert!(used.contains(key.as_str()), "{key} is not used");
    }
}

#[gpui::test]
fn each_preview_is_logged_once_and_without_names(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let logs = folder.0.join("logs");
    backend_core::logs::start_logging(&logs, "app").unwrap();
    let path = folder.file("private-name.txt", "private text");
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| text(preview).is_some());
    backend_core::logs::flush(Duration::from_secs(5));

    let log: String =
        fs::read_dir(&logs).unwrap().map(|file| fs::read_to_string(file.unwrap().path()).unwrap()).collect();
    assert!(!log.contains("private"));
    let mut jobs = std::collections::HashMap::<u64, Vec<String>>::new();
    for line in log.lines().map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()) {
        if let Some(event) = line["event"].as_str().and_then(|event| event.strip_prefix("preview.open.")) {
            jobs.entry(line["job"].as_u64().unwrap()).or_default().push(event.into());
        }
    }
    // Other tests may write to the same log at the same time.
    let has = |wanted: [&str; 2]| jobs.values().any(|events| *events == wanted);
    assert!(has(["start", "done"]) && has(["start", "cancelled"]), "{jobs:?}");
    assert!(jobs.values().all(|events| events.len() <= 2));
}

fn around(paths: &[&PathBuf]) -> Vec<Wanted> {
    let one = |path: &&PathBuf| Wanted { id: 0, path: (*path).clone(), size: 0, modified: None };
    paths.iter().map(one).collect()
}

#[gpui::test]
fn small_pictures_below_lead_to_the_other_files_and_leave_no_memory(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let first = folder.file("a.bmp", bmp(300, 200, [9, 20, 200]));
    let second = folder.file("b.bmp", bmp(300, 200, [200, 20, 9]));
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &first, cx);
    preview.update(cx, |preview, cx| preview.show_around(around(&[&first, &second]), cx));
    wait(&preview, cx, |preview, _| preview.strip.pictures().iter().all(Option::is_some));
    let events = Rc::new(RefCell::new(Vec::new()));
    let kept = events.clone();
    cx.update(|_, cx| cx.subscribe(&preview, move |_, event, _| kept.borrow_mut().push(event.clone())).detach());
    let at = cx.debug_bounds("preview-small-1").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(*events.borrow(), [PreviewEvent::Go(second.clone())]);

    // The next file keeps the pictures that are here.
    let before = preview.read_with(cx, |preview, _| preview.strip.pictures());
    show(&preview, &second, cx);
    preview.update(cx, |preview, cx| preview.show_around(around(&[&second, &first]), cx));
    let after = preview.read_with(cx, |preview, _| preview.strip.pictures());
    assert_eq!((&before[0], &before[1]), (&after[1], &after[0]));

    let weak: Vec<_> = before.iter().flatten().map(Arc::downgrade).collect();
    drop((before, after));
    preview.update(cx, |preview, cx| preview.hide(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(weak.iter().all(|picture| picture.upgrade().is_none()));
}

#[gpui::test]
fn a_far_file_says_how_much_is_here_and_can_be_stopped(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", bmp(300, 200, [9, 20, 200]));
    let (preview, _, cx) = open_window(&folder, cx);
    let progress = |preview: &mut Preview, window: &mut Window, cx: &mut Context<Preview>| {
        preview.fill(media::Preview::Progress { done: 32 << 20, total: 84 << 20 }, 100, window, cx);
    };
    show(&preview, &path, cx);
    // Stands for a file that is still on its way.
    preview.update_in(cx, |preview, window, cx| {
        preview.shown.as_mut().unwrap().opening = Task::ready(());
        progress(preview, window, cx);
        assert!(preview.shown.as_ref().unwrap().progress.is_none(), "too early for numbers");
    });
    cx.executor().advance_clock(SLOW);
    cx.run_until_parked();
    assert!(cx.debug_bounds("preview-waiting").is_some() && cx.debug_bounds("preview-open").is_none());

    preview.update_in(cx, |preview, window, cx| {
        preview.shown.as_mut().unwrap().started -= VERY_SLOW;
        progress(preview, window, cx);
        let small = media::Picture { width: 1, height: 1, pixels: vec![9, 9, 9, 255] };
        preview.fill(media::Preview::Small(small), 100, window, cx);
    });
    cx.run_until_parked();
    let cancel = cx.debug_bounds("preview-cancel").unwrap().center();
    cx.simulate_click(cancel, Modifiers::default());
    cx.run_until_parked();
    // The small copy stays, and nothing draws any more.
    assert!(
        preview.read_with(cx, |preview, _| picture(preview).is_some() && !preview.shown.as_ref().unwrap().is_loading)
    );
    assert!(cx.debug_bounds("preview-open").is_some());
    assert_eq!(tools::of(32 << 20, 84 << 20), "32 of 84 MB");
    assert_eq!(tools::of(900 << 10, 84 << 20), "900 KB of 84 MB");
}

#[gpui::test]
fn text_has_the_size_from_settings_and_can_be_copied(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let long = "x".repeat(300);
    let path = folder.file("a.txt", format!("one\n\n{long}\nfour"));
    let (preview, _, cx) = open_window(&folder, cx);
    let engine = cx.update(|_, cx| Backend::engine(cx));
    let mut heights = Vec::new();
    for size in [14, 20] {
        engine.settings.change(move |settings| settings.code_text_size = size).unwrap();
        show(&preview, &path, cx);
        wait(&preview, cx, |preview, _| text(preview).is_some());
        let view = preview.read_with(cx, |preview, _| text(preview).unwrap());
        heights.push(view.read_with(cx, |view, _| view.row_height()));
        assert_eq!(view.read_with(cx, |view, _| (view.lines(), view.bytes())), (Some(4), 310));
    }
    assert_eq!(heights, [px(25.), px(36.)]);
    let view = preview.read_with(cx, |preview, _| text(preview).unwrap());
    assert_eq!(view.read_with(cx, |view, _| view.all()), format!("one\n\n{long}\nfour"));
}

#[gpui::test]
fn delete_asks_the_window_and_closes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", bmp(30, 20, [9, 20, 200]));
    let (preview, commands, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| picture(preview).is_some());
    preview.update_in(cx, |preview, window, cx| preview.delete(window, cx));
    cx.run_until_parked();
    assert!(!preview.read_with(cx, |preview, _| preview.is_open()));
    let [Command::Work(FileWork::Delete { items, forever: false })] = &commands.borrow()[..] else { panic!() };
    assert_eq!(*items, [path]);
}

/// Run it with `--ignored --nocapture` in a release build to see the numbers for the story.
#[gpui::test]
#[ignore = "measures time"]
fn speed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let photo = folder.file("a.bmp", bmp(4000, 3000, [1, 2, 3]));
    let page = folder.file("a.txt", "a normal line of text in a normal file\n".repeat(50_000));
    let (preview, _, cx) = open_window(&folder, cx);
    for name in ["first", "again"] {
        for (kind, path) in [("picture", &photo), ("text", &page)] {
            let start = Instant::now();
            show(&preview, path, cx);
            wait(&preview, cx, |preview, _| text(preview).is_some() || picture(preview).is_some());
            eprintln!("{kind}, {name}: something to see after {:?}", start.elapsed());
            wait(&preview, cx, |preview, cx| {
                text(preview).is_some() || state(preview, cx).is_some_and(|state| state.pixels.0 > 256)
            });
            eprintln!("{kind}, {name}: sharp after {:?}", start.elapsed());
        }
    }
}

fn other(preview: &Preview) -> Option<&closer::Other> {
    preview.shown.as_ref()?.closer.other.as_ref()
}

fn first_bytes(preview: &Preview, cx: &gpui::App) -> Option<String> {
    let closer::Other::Bytes(view) = other(preview)? else { return None };
    view.read(cx).shown_row(0)
}

#[gpui::test]
fn any_file_shows_its_bytes_and_goes_back_to_its_own_look(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let bytes: Vec<u8> = (0..2_000_000_u32).flat_map(|number| (number * 16).to_be_bytes()).collect();
    let path = folder.file("a.zzz", &bytes);
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    wait(&preview, cx, |preview, _| problem(preview).is_some());
    cx.simulate_keystrokes("b");
    wait(&preview, cx, |preview, cx| first_bytes(preview, cx).is_some());
    let row = |preview: &Preview, cx: &gpui::App| first_bytes(preview, cx).unwrap_or_default();
    preview.read_with(cx, |preview, cx| assert!(row(preview, cx).starts_with("00 00 00 00 00 00 00 10  ")));
    cx.simulate_keystrokes("down");
    preview.read_with(cx, |preview, cx| assert!(row(preview, cx).starts_with("00 00 00 40 ")));
    // Far away, where nothing was read yet.
    cx.simulate_keystrokes("end");
    let last = format!("{:02X?}", (1_999_999_u32 * 16).to_be_bytes()).replace([',', '[', ']'], "");
    let has_last = |preview: &Preview, cx: &gpui::App| {
        let Some(closer::Other::Bytes(view)) = other(preview) else { return false };
        (0..60).filter_map(|at| view.read(cx).shown_row(at)).any(|row| row.contains(&last))
    };
    wait(&preview, cx, has_last);
    cx.simulate_keystrokes("b");
    preview.read_with(cx, |preview, _| assert!(other(preview).is_none() && problem(preview) == Some("no_preview")));
}

#[gpui::test]
fn the_details_of_a_picture_are_one_sheet(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let path = folder.file("a.bmp", bmp(300, 200, [9, 20, 200]));
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    // Nothing to look at closer yet.
    cx.simulate_keystrokes("i");
    preview.read_with(cx, |preview, _| assert!(other(preview).is_none()));
    wait(&preview, cx, |preview, _| picture(preview).is_some());
    cx.simulate_keystrokes("i");
    let is_here = |preview: &Preview, cx: &gpui::App| matches!(other(preview), Some(closer::Other::Sheet(view)) if view.read(cx).is_here());
    wait(&preview, cx, is_here);
    assert!(cx.debug_bounds("preview-sheet").is_some());
    cx.simulate_keystrokes("i");
    preview.read_with(cx, |preview, _| assert!(other(preview).is_none() && picture(preview).is_some()));
}

#[gpui::test]
fn a_folder_shows_what_is_inside_and_opens_its_newest_file(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let shown = folder.0.join("shown");
    fs::create_dir_all(shown.join("deep")).unwrap();
    fs::write(shown.join("deep").join("new.txt"), "hello").unwrap();
    let (preview, _, cx) = open_window(&folder, cx);
    show(&preview, &shown, cx);
    let done = |preview: &Preview, cx: &gpui::App| match preview.shown.as_ref().map(|shown| &shown.content) {
        Some(Content::Folder(view)) => view.read(cx).inside().is_done,
        _ => false,
    };
    wait(&preview, cx, done);
    let sum = preview.read_with(cx, |preview, cx| match &preview.shown.as_ref().unwrap().content {
        Content::Folder(view) => view.read(cx).inside().sum,
        _ => unreachable!(),
    });
    assert_eq!((sum.files, sum.folders, sum.size), (1, 1, 5));
    let new = cx.debug_bounds("preview-new-file-0").unwrap().center();
    cx.simulate_click(new, Modifiers::default());
    wait(&preview, cx, |preview, cx| !visible(preview, cx).is_empty());
    preview.read_with(cx, |preview, cx| assert_eq!(visible(preview, cx)[0].1, "hello"));
}
