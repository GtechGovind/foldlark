//! The page in a window without a screen, with folders in place of memory cards.

use std::{
    cell::RefCell,
    fs,
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use backend_core::items::ItemPath;
use backend_engine::{
    Engine,
    operations::{Event, Phone, PhoneItem, Task as FileTask},
};
use gpui::{Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::ui::theme;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("import-page-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join(r"card\DCIM")).unwrap();
        Self(folder)
    }

    fn shoot(&self, name: &str) {
        fs::write(self.0.join(r"card\DCIM").join(name), name).unwrap();
    }

    fn card(&self) -> Source {
        Source::Card(self.0.join("card"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Asked = Rc<RefCell<Vec<Command>>>;

fn page<'a>(folder: &Folder, cx: &'a mut TestAppContext) -> (Entity<ImportView>, Asked, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    let asked = Asked::default();
    let heard = asked.clone();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        let engine = Engine::new(&folder.0.join("data"));
        let to = folder.0.join("photos").to_string_lossy().into_owned();
        engine.settings.change(|settings| settings.import_folder = to).unwrap();
        Backend::install(engine, cx);
        theme::apply(&Settings::default(), cx);
    });
    let run: Run = Rc::new(move |command, _, _| heard.borrow_mut().push(command));
    let (view, cx) = cx.add_window_view(|window, cx| ImportView::new(run, window, cx));
    // What is really plugged in is told first. The tests go on with their own.
    until(&view, cx, |view| view.cameras.is_some());
    (view, asked, cx)
}

fn until(view: &Entity<ImportView>, cx: &mut VisualTestContext, is_so: impl Fn(&ImportView) -> bool) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if view.read_with(cx, |view, _| is_so(view)) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "it never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn is_counted(view: &ImportView) -> bool {
    view.found.is_ok_and(|found| found.is_done)
}

fn plug_in(view: &Entity<ImportView>, cameras: Vec<Source>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.show_cameras(cameras, cx));
}

#[gpui::test]
fn a_card_is_counted_imported_and_then_has_nothing_new(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.shoot("IMG_20240102_101112.jpg");
    folder.shoot("IMG_20240103_101112.jpg");
    let (view, asked, cx) = page(&folder, cx);
    plug_in(&view, vec![folder.card()], cx);
    until(&view, cx, is_counted);
    view.read_with(cx, |view, _| assert_eq!(view.found.unwrap().new, 2));

    view.update_in(cx, |view, window, cx| {
        view.start(window, cx);
        // A second press does nothing.
        view.start(window, cx);
    });
    cx.run_until_parked();
    let import = match &asked.borrow()[..] {
        [Command::Work(FileWork::Import(import))] => import.clone(),
        other => panic!("{other:?}"),
    };
    let job = cx.update(|_, cx| Backend::engine(cx).operations.start(FileTask::Import(import))).unwrap();
    let summary = loop {
        if let Event::Finished(summary) = job.next_blocking().unwrap() {
            break summary;
        }
    };
    assert_eq!((summary.done, summary.problem), (2, None));
    assert!(folder.0.join(r"photos\2024\2024-01-02\IMG_20240102_101112.jpg").is_file());

    view.update(cx, |view, cx| view.look_again(cx));
    until(&view, cx, is_counted);
    view.read_with(cx, |view, _| {
        assert_eq!((view.found.unwrap().new, view.found.unwrap().here), (0, 2));
        assert!(!view.can_import() && !view.is_importing);
    });
}

#[gpui::test]
fn a_camera_that_is_taken_out_leaves_the_page_and_comes_back(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.shoot("1.jpg");
    let (view, _, cx) = page(&folder, cx);
    let gone = Source::Card(folder.0.join("gone"));
    plug_in(&view, vec![gone.clone()], cx);
    until(&view, cx, |view| view.found == Err("drive_gone"));
    assert_eq!(draw::reason("drive_gone"), "tools.import.gone");
    // The one that is chosen stays chosen while it is here.
    plug_in(&view, vec![folder.card(), gone], cx);
    view.read_with(cx, |view, _| assert_eq!(view.chosen, Some(Source::Card(folder.0.join("gone")))));
    plug_in(&view, vec![folder.card()], cx);
    until(&view, cx, is_counted);
    plug_in(&view, Vec::new(), cx);
    view.read_with(cx, |view, _| assert!(view.chosen.is_none() && !view.can_import()));
}

fn phone_item(id: &str, is_folder: bool) -> PhoneItem {
    PhoneItem { id: id.into(), name: id.into(), is_folder, size: 5, taken: None }
}

#[gpui::test]
fn files_of_a_phone_are_chosen_with_mouse_and_keys(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (view, _, cx) = page(&folder, cx);
    plug_in(&view, vec![Source::Phone(Phone { id: "none".into(), name: String::new() })], cx);
    view.update_in(cx, |view, window, cx| view.browse(Vec::new(), window, cx));
    // There is no such phone. Then its files come as if there were one.
    until(&view, cx, |view| view.browse.as_ref().is_some_and(|browse| !browse.is_reading()));
    view.update(cx, |view, cx| {
        assert_eq!(view.browse.as_ref().unwrap().problem(), Some("drive_gone"));
        view.pretend(vec![phone_item("b10.jpg", false), phone_item("b2.jpg", false), phone_item("DCIM", true)], cx);
    });
    cx.run_until_parked();
    let names = |view: &ImportView| view.browse.as_ref().unwrap().chosen_names();
    let click = |at: &'static str, cx: &mut VisualTestContext| {
        let at = cx.debug_bounds(at).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    click("choose-0", cx);
    click("phone-file-1", cx);
    view.read_with(cx, |view, _| assert_eq!(names(view), ["DCIM", "b2.jpg"]));
    // Enter on the name that has the keyboard takes it away again.
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke });
    view.read_with(cx, |view, _| assert_eq!(names(view), ["DCIM"]));
    // A folder opens, and Backspace goes back out of it and then to the page.
    click("phone-file-0", cx);
    view.read_with(cx, |view, _| assert_eq!(view.browse.as_ref().unwrap().depth(), 1));
    cx.simulate_keystrokes("backspace");
    view.read_with(cx, |view, _| assert_eq!(view.browse.as_ref().unwrap().depth(), 0));
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |view, _| assert!(view.browse.is_none()));
}

#[test]
fn a_card_is_named_by_its_letter() {
    assert_eq!(draw::name(&Source::Card(ItemPath::from(Path::new(r"E:\")))), "Memory card (E:)");
    assert_eq!(draw::name(&Source::Phone(Phone { id: String::new(), name: "Mine".into() })), "Mine");
}
