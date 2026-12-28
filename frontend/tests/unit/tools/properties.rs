//! The window with the real engine and real files. What it asks for is heard here, and done by the engine.

use std::{
    cell::RefCell,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use backend_core::operations::edits::ON;
use backend_engine::Engine;
use gpui::{IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, div, prelude::*, px, size};
use gpui_component::Root;

use super::*;
use crate::ui;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("properties-view-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// Silence that can have a title.
    fn song(&self, name: &str) -> PathBuf {
        let frame: Vec<u8> = [0xFF, 0xFB, 0x90, 0x64].into_iter().chain([0; 413]).collect();
        self.file(name, frame.repeat(200))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

struct Test<'a> {
    view: Entity<Properties>,
    asked: Rc<RefCell<Vec<Command>>>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Test<'a> {
    fn new(items: Vec<PathBuf>, cx: &'a mut TestAppContext) -> Self {
        let mut test = Self::open(items, cx);
        test.until("everything is read", |view| view.contents.is_done || view.failed.is_some());
        test
    }

    fn open(items: Vec<PathBuf>, cx: &'a mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            ui::theme::apply(&backend_core::settings::Settings::default(), cx);
            Backend::install(Engine::new(Path::new("")), cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let empty = cx.new(|_| Empty);
            Root::new(empty, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.simulate_accessibility_activation();
        let asked = Rc::new(RefCell::new(Vec::new()));
        let heard = asked.clone();
        let run: Run = Rc::new(move |command, _, _| heard.borrow_mut().push(command));
        let view = cx.update(|window, cx| show(items, run, window, cx));
        Self { view, asked, cx }
    }

    fn until(&mut self, what: &str, is_so: impl Fn(&Properties) -> bool) {
        let started = Instant::now();
        loop {
            self.cx.run_until_parked();
            if self.view.read_with(self.cx, |view, _| is_so(view)) {
                return self.draw();
            }
            assert!(started.elapsed() < Duration::from_secs(60), "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn draw(&mut self) {
        for _ in 0..2 {
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
            self.cx.run_until_parked();
        }
    }

    fn shows(&mut self, name: &'static str) -> bool {
        self.draw();
        self.cx.debug_bounds(name).is_some()
    }

    fn click(&mut self, name: &'static str) {
        self.draw();
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.draw();
    }

    fn heard(&mut self) -> String {
        self.draw();
        self.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    }

    /// What Save asked for.
    #[allow(clippy::type_complexity)]
    fn saved(&mut self) -> Option<(Vec<PathBuf>, Vec<(Field, Option<String>)>, bool)> {
        self.cx.run_until_parked();
        match self.asked.borrow_mut().pop() {
            Some(Command::Work(FileWork::Edit { items, changes, inside })) => Some((items, changes, inside)),
            _ => None,
        }
    }
}

fn on(field: Field) -> (Field, Option<String>) {
    (field, Some(ON.into()))
}

#[gpui::test]
fn one_file_is_told_and_nothing_changes_with_cancel(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("notes.txt", "12345");
    let before = file.metadata().unwrap().file_attributes();
    let mut test = Test::new(vec![file.clone()], cx);
    let heard = test.heard();
    for fact in ["notes.txt", "Kind: Text", "Size: 5 bytes (5 bytes)", "Created: Today"] {
        assert!(heard.contains(fact), "{fact} is missing in {heard}");
    }
    assert!(!test.shows("properties.page.details"), "a text file has no details");
    test.click("properties.hidden");
    assert!(test.view.read_with(test.cx, |view, _| view.can_save()));
    test.click("properties-cancel");
    assert!(!test.shows("properties"));
    assert!(test.saved().is_none());
    assert_eq!(file.metadata().unwrap().file_attributes(), before);
}

#[gpui::test]
fn save_asks_only_for_what_is_different(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("a.txt", "1");
    let mut test = Test::new(vec![file.clone()], cx);
    test.click("properties.hidden");
    test.click("properties.read_only");
    // There and back again is no change.
    test.click("properties.read_only");
    test.click("properties-save");
    assert_eq!(test.saved(), Some((vec![file], vec![on(Field::Hidden)], false)));
    assert!(!test.shows("properties"));
}

#[gpui::test]
fn many_files_show_what_they_do_not_share(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (one, two) = (folder.song("a.mp3"), folder.song("b.mp3"));
    fs::write(format!("{}:other", two.display()), "x").unwrap();
    let title = |text: &str| (Field::Detail("System.Title".into()), Some(text.to_owned()));
    let engine = Engine::new(&folder.0.join("data"));
    for (file, text) in [(&one, "A"), (&two, "B")] {
        let task = backend_engine::operations::Task::Edit {
            items: vec![file.clone()],
            changes: vec![title(text)],
            inside: false,
        };
        let job = engine.operations.start(task).unwrap();
        while job.next_blocking().is_some() {}
    }
    drop(engine);
    let mut test = Test::new(vec![one.clone(), two.clone()], cx);
    assert!(test.heard().contains("2 items"));
    test.click("properties.page.details");
    let value = |test: &mut Test, name: &str| {
        let field = Field::Detail(name.into());
        test.view.read_with(test.cx, |view, _| view.now(&field)).unwrap()
    };
    assert_eq!(value(&mut test, "System.Title"), Value::Different);
    // Typing and taking it away again leaves the different titles alone.
    test.click("properties.detail.title");
    test.cx.simulate_input("x");
    assert_eq!(value(&mut test, "System.Title"), Value::Same(Some("x".into())));
    test.cx.simulate_keystrokes("backspace");
    assert_eq!(value(&mut test, "System.Title"), Value::Different);
    test.click("properties.detail.artist");
    test.cx.simulate_input("Both");
    test.click("star-4");
    // Enter in a box saves too.
    test.click("properties.detail.album");
    test.cx.simulate_keystrokes("enter");
    let wanted = vec![
        (Field::Detail("System.Music.Artist".into()), Some("Both".into())),
        (Field::Detail("System.Rating".into()), Some("75".into())),
    ];
    assert_eq!(test.saved(), Some((vec![one, two], wanted, false)));
}

#[gpui::test]
fn a_year_needs_a_number(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut test = Test::new(vec![folder.song("a.mp3")], cx);
    test.click("properties.page.details");
    test.click("properties.detail.year");
    test.cx.simulate_input("soon");
    assert!(test.heard().contains("Year and track need a number."));
    test.click("properties-save");
    assert!(test.shows("properties") && test.saved().is_none());
    test.cx.simulate_keystrokes("ctrl-a");
    test.cx.simulate_input("1999");
    test.click("properties-save");
    assert_eq!(test.saved().unwrap().1, [(Field::Detail("System.Media.Year".into()), Some("1999".into()))]);
}

#[gpui::test]
fn marks_can_go_for_everything_inside(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.file("in/a", "12");
    folder.file("in/deep/b", "3");
    let mut test = Test::new(vec![folder.0.join("in")], cx);
    let heard = test.heard();
    assert!(heard.contains("Inside: Files: 2, folders: 1") && !heard.contains("Read-only"), "{heard}");
    assert!(!test.shows("properties.inside"));
    test.click("properties.hidden");
    test.click("properties.inside");
    test.click("properties-save");
    assert_eq!(test.saved(), Some((vec![folder.0.join("in")], vec![on(Field::Hidden)], true)));
}

#[gpui::test]
fn a_file_that_is_gone_says_so(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut test = Test::new(vec![folder.0.join("gone.txt")], cx);
    assert!(test.shows("properties-problem"));
    test.cx.simulate_keystrokes("escape");
    assert!(!test.shows("properties"));
}

#[gpui::test]
fn a_download_shows_its_address_and_can_be_unblocked(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("a.txt", "1");
    let mark = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.txt\r\n";
    fs::write(format!("{}:Zone.Identifier", file.display()), mark).unwrap();
    let mut test = Test::new(vec![file.clone()], cx);
    assert!(test.heard().contains("Downloaded from: https://example.com/a.txt"));
    test.click("properties.blocked");
    test.click("properties.blocked");
    assert!(!test.view.read_with(test.cx, |view, _| view.can_save()), "there and back again");
    test.click("properties.blocked");
    test.click("properties-save");
    assert_eq!(test.saved(), Some((vec![file], vec![(Field::Origin, None)], false)));
}

/// A shortcut with a comment, arguments and nothing it opens.
fn shortcut() -> Vec<u8> {
    let mut link = vec![0x4C, 0, 0, 0, 1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    // It has a name and arguments, in UTF-16.
    link.extend(0xA4_u32.to_le_bytes());
    link.resize(0x4C, 0);
    link[60] = 1;
    for text in ["Old", "/a"] {
        link.extend((text.len() as u16).to_le_bytes());
        link.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    }
    link.extend([0; 4]);
    link
}

#[gpui::test]
fn a_shortcut_is_edited_in_place(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("to.lnk", shortcut());
    let mut test = Test::new(vec![file.clone()], cx);
    let now = |test: &mut Test, field: Field| test.view.read_with(test.cx, |view, _| view.now(&field)).unwrap();
    assert_eq!(now(&mut test, Field::ShortcutComment), Value::Same(Some("Old".into())));
    assert_eq!(now(&mut test, Field::ShortcutArguments), Value::Same(Some("/a".into())));
    test.click("properties.shortcut.target");
    test.cx.simulate_input(r"C:\Windows\notepad.exe");
    test.click("properties-save");
    let wanted = vec![(Field::ShortcutTarget, Some(r"C:\Windows\notepad.exe".to_owned()))];
    assert_eq!(test.saved(), Some((vec![file], wanted, false)));
}

#[gpui::test]
fn a_library_gets_and_loses_folders(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let library = r#"<?xml version="1.0" encoding="UTF-8"?>
        <libraryDescription xmlns="http://schemas.microsoft.com/windows/2009/library"><version>1</version>
        <searchConnectorDescriptionList/></libraryDescription>"#;
    let file = folder.file("My.library-ms", library);
    let mut test = Test::new(vec![file], cx);
    let folders = [PathBuf::from(r"C:\a"), r"C:\b".into(), r"c:\A".into()];
    test.view.clone().update(test.cx, |view, cx| view.add_to_library(&folders, cx));
    assert!(test.heard().contains(r"Take out C:\\b"));
    test.click("library-remove-0");
    // The last one stays.
    test.click("library-remove-0");
    test.click("properties-save");
    assert_eq!(test.saved().unwrap().1, [(Field::LibraryFolders, Some(r"C:\b".into()))]);
}

#[gpui::test]
fn a_folder_gets_a_colour_or_an_icon(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut test = Test::new(vec![folder.0.join("")], cx);
    test.cx.update(|_, cx| Backend::install(Engine::new(&folder.0.join("data")), cx));
    test.click("properties.look.green");
    test.until("the icon is made", |view| view.can_save());
    let Some(Value::Same(Some(look))) = test.view.read_with(test.cx, |view, _| view.now(&Field::FolderIcon)) else {
        panic!("no look");
    };
    assert!(Path::new(look.strip_suffix(",0").unwrap()).is_file());
    test.click("look-usual");
    assert!(!test.view.read_with(test.cx, |view, _| view.can_save()));
    test.view.clone().update(test.cx, |view, cx| view.use_icon(&[r"C:\a.txt".into()], cx));
    assert!(!test.view.read_with(test.cx, |view, _| view.can_save()));
    test.view.clone().update(test.cx, |view, cx| view.use_icon(&[r"C:\a.ico".into()], cx));
    test.click("properties-save");
    assert_eq!(test.saved().unwrap().1, [(Field::FolderIcon, Some(r"C:\a.ico,0".into()))]);
}

#[gpui::test]
fn how_a_file_is_kept_is_told_in_plain_words(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("a.txt", "1");
    fs::hard_link(&file, folder.0.join("b.txt")).unwrap();
    fs::write(format!("{}:note", file.display()), "x").unwrap();
    let mut test = Test::new(vec![file], cx);
    let heard = test.heard();
    assert!(heard.contains("One file with 2 names.") && heard.contains("More data is hidden in it: note"), "{heard}");
}

#[gpui::test]
fn the_safety_page_says_who_can_do_what(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("photo.jpg.exe", "no program");
    let mut test = Test::new(vec![file], cx);
    assert!(test.shows("properties-pretends"));
    test.click("properties.page.safety");
    test.until("the rights are read", |view| matches!(view.safety, safety::Safety::Known(_)));
    let heard = test.heard();
    assert!(heard.contains("Signed by: Nobody") && heard.contains("You can: do everything"), "{heard}");
    assert!(heard.contains(": do everything") && test.shows("rights-change"));
}

#[gpui::test]
fn a_page_that_cannot_be_read_gives_the_reason(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("a.txt", "1");
    let mut test = Test::new(vec![file.clone()], cx);
    fs::remove_file(&file).unwrap();
    test.click("properties.page.safety");
    test.until("the reason is here", |view| matches!(view.safety, safety::Safety::Failed("not_found")));
    assert!(test.shows("properties-problem"));
}

#[gpui::test]
fn hidden_parts_are_listed_and_opened(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let file = folder.file("a.txt", "abc");
    fs::hard_link(&file, folder.0.join("b.txt")).unwrap();
    fs::write(format!("{}:note", file.display()), "written inside").unwrap();
    let mut test = Test::new(vec![file], cx);
    test.click("properties.page.hood");
    test.until("the parts are read", |view| view.under.is_read());
    let heard = test.heard();
    assert!(heard.contains("note, 14 bytes") && heard.contains("b.txt"), "{heard}");
    test.click("stream-0");
    test.until("the text is read", |view| view.under.shows_text());
    assert!(test.heard().contains("written inside"));
    test.click("stream-0");
    assert!(!test.shows("stream-text"));
    test.click("sum-start");
    test.until("the checksum is there", |view| view.under.has_sum());
    assert!(test.heard().contains("Checksum: ba7816bf8f01cfea"));
    test.click("name-0");
    assert!(matches!(test.asked.borrow_mut().pop(), Some(Command::Reveal(place)) if place.ends_with("b.txt")));
    assert!(!test.shows("properties"));
}

/// Only reads the real drive. How it feels is made up afterwards.
#[gpui::test]
fn a_drive_tells_its_health_and_never_invents_it(cx: &mut TestAppContext) {
    use backend_engine::properties::{Condition, DiskReport};
    let drive = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    let mut test = Test::open(vec![drive], cx);
    test.until("the disk has answered", |view| view.drive.disk.is_some());
    let heard = test.heard();
    for fact in ["Kind: Drive", "Space: ", "File system: ", "Health: "] {
        assert!(heard.contains(fact), "{fact} is missing in {heard}");
    }
    // Counting a whole drive would take minutes.
    assert!(!heard.contains("so far") && !heard.contains("Hidden:"), "{heard}");

    let mut with = |disk: Option<Option<DiskReport>>| {
        test.view.update(test.cx, |view, cx| {
            view.drive.disk = disk;
            cx.notify();
        });
        test.heard()
    };
    let report = |condition, used, warmth| Some(Some(DiskReport { condition, used, warmth }));
    let silent = with(report(Condition::NotReported, None, None));
    assert!(silent.contains("Health: Not reported") && !silent.contains("Good"), "{silent}");
    assert!(!silent.contains("Life used") && !silent.contains("Temperature"), "{silent}");
    let failing = with(report(Condition::Failing, Some(120), Some(41)));
    for fact in ["Health: It is failing. Copy your files now.", "Life used: 120%", "Temperature: 41 °C"] {
        assert!(failing.contains(fact), "{fact} is missing in {failing}");
    }
    assert!(with(None).contains("Health: Reading"));
    // A network drive or a disc.
    assert!(!with(Some(None)).contains("Health"));
}

#[test]
fn every_condition_has_words() {
    use backend_engine::properties::Condition::*;
    for condition in [Good, TooHot, WornOut, Problem, Failing, Asleep, NotReported] {
        let key = drive::words(condition);
        assert_ne!(t(key), key);
    }
}
