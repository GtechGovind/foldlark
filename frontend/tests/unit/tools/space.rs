use std::{cell::RefCell, path::PathBuf, rc::Rc};

use backend_core::settings::Settings;
use backend_engine::{
    Engine,
    drives::{DriveKind, Space as Room, Volume},
    leftovers::Kind,
    sizes::Total,
    space::Part,
};
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext, px as pixels, size as area};
use gpui_component::Root;

use super::*;
use crate::{
    app::FileWork,
    tools::space_map::{Area, areas, shown},
    ui::theme,
};

fn part(path: &str, bytes: u64, is_folder: bool) -> Part {
    Part { path: path.into(), is_folder, total: Total { bytes, files: 1, is_partial: false } }
}

#[test]
fn boxes_are_as_large_as_their_share_and_fill_the_map() {
    let sizes = [600, 300, 200, 200, 100, 60, 30, 10];
    let areas = areas(&sizes);
    let total: u64 = sizes.iter().sum();
    for (area, size) in areas.iter().zip(sizes) {
        assert!((area.width * area.height - size as f64 / total as f64).abs() < 1e-9);
        assert!(area.x >= -1e-9 && area.y >= -1e-9);
        assert!(area.x + area.width <= 1.0 + 1e-9 && area.y + area.height <= 1.0 + 1e-9);
    }
    let apart = |a: &Area, b: &Area| {
        let across = |x: f64, width: f64, other: f64| x + width <= other + 1e-9;
        across(a.x, a.width, b.x)
            || across(b.x, b.width, a.x)
            || across(a.y, a.height, b.y)
            || across(b.y, b.height, a.y)
    };
    for (at, one) in areas.iter().enumerate() {
        assert!(areas[at + 1..].iter().all(|other| apart(one, other)));
    }
    assert!(super::super::space_map::areas(&[]).is_empty() && super::super::space_map::areas(&[0, 0]).is_empty());
}

#[test]
fn small_parts_go_together() {
    let parts = vec![part(r"C:\a", 900, true), part(r"C:\b", 99, true), part(r"C:\c", 1, false)];
    let total = Total { bytes: 1000, files: 9, is_partial: false };
    let space = Space { parts, total, largest: Vec::new() };
    let (large, others) = shown(&space);
    assert_eq!((large.len(), others), (2, 1));
    // Files with several names can make the parts more than the whole.
    let space = Space { parts: vec![part("a", 600, true), part("b", 600, true)], total, largest: Vec::new() };
    assert_eq!(shown(&space).1, 0);
    assert_eq!(shown(&Space::default()), (&[][..], 0));
}

type Asked = Rc<RefCell<Vec<Command>>>;

fn open<'a>(name: &str, cx: &'a mut TestAppContext) -> (Entity<SpaceView>, Asked, &'a mut VisualTestContext) {
    let data = crate::free_folder::free_folder(name);
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        Backend::install(Engine::new(&data), cx);
        theme::apply(&Settings::default(), cx);
    });
    let asked = Asked::default();
    let seen = asked.clone();
    let run: Run = Rc::new(move |command, _, _| seen.borrow_mut().push(command));
    let mut made = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut view = SpaceView::new(Some('Y'), run, cx);
            // Only the test decides what it shows.
            view._drives = Task::ready(());
            view
        });
        made = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.simulate_resize(area(pixels(1100.), pixels(800.)));
    (made.unwrap(), asked, cx)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let place = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there"));
    cx.simulate_click(place.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_map_goes_into_folders_and_shows_files(cx: &mut TestAppContext) {
    let (view, asked, cx) = open("map", cx);
    let drive = |root: &str| {
        let space = Room { free: 1, total: 4 };
        let volume = Volume { name: "Data".into(), file_system: "NTFS".into(), space };
        Drive { root: root.into(), kind: DriveKind::Fixed, state: DriveState::Ready(volume) }
    };
    let show = |view: &mut SpaceView, cx: &mut Context<SpaceView>| {
        view.reading = Task::ready(());
        let total = Total { bytes: 100, files: 1200, is_partial: true };
        let parts = vec![part(r"Y:\films", 70, true), part(r"Y:\big.iso", 30, false)];
        view.map = Some(Ok(Space { parts, total, largest: Vec::new() }));
        cx.notify();
    };
    view.update(cx, |view, cx| {
        // The page does not go elsewhere while the asked drive is not here yet.
        view.show_drives(vec![drive(r"X:\")], Some('Y'), cx);
        assert_eq!(view.at, None);
        view.show_drives(vec![drive(r"X:\"), drive(r"Y:\")], Some('Y'), cx);
        assert_eq!(view.at, Some(PathBuf::from(r"Y:\")));
        show(view, cx);
    });
    cx.run_until_parked();
    // The top of a drive has nothing above it.
    assert!(cx.debug_bounds("space-up").is_none());
    let (folder, file) = (cx.debug_bounds("space-part-0").unwrap(), cx.debug_bounds("space-part-1").unwrap());
    assert!(folder.size.width * folder.size.height.as_f32() > file.size.width * file.size.height.as_f32());
    click(cx, "space-part-1");
    assert!(matches!(&asked.borrow()[..], [Command::Reveal(path)] if path.ends_with("big.iso")));
    click(cx, "space-part-0");
    assert_eq!(view.read_with(cx, |view, _| view.at.clone()), Some(PathBuf::from(r"Y:\films")));
    view.update(cx, show);
    cx.run_until_parked();
    click(cx, "space-up");
    assert_eq!(view.read_with(cx, |view, _| view.at.clone()), Some(PathBuf::from(r"Y:\")));

    // The drive goes away, and the page moves to one that is here.
    view.update(cx, |view, cx| view.show_drives(vec![drive(r"X:\")], Some('Y'), cx));
    assert_eq!(view.read_with(cx, |view, _| view.at.clone()), Some(PathBuf::from(r"X:\")));
}

#[gpui::test]
fn nothing_is_deleted_without_a_tick(cx: &mut TestAppContext) {
    let (view, asked, cx) = open("list", cx);
    let line = |name: &str, items: &[&str]| Line {
        path: PathBuf::from(r"Y:\temp").join(name),
        items: items.iter().map(PathBuf::from).collect(),
        bytes: 10,
        kind: Some(Kind::Cache),
    };
    view.update(cx, |view, cx| {
        view.show = Show::CleanUp;
        view.lines = vec![line("one", &["a", "b"]), line("two", &["c"])];
        view.list_state = ListState::Done { has_more: false };
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "space-delete");
    assert!(asked.borrow().is_empty());
    click(cx, "space-line-0");
    click(cx, "space-delete");
    let deleted = |command: &Command| match command {
        Command::Work(FileWork::DeleteAsking(items)) => items.len(),
        _ => 0,
    };
    assert_eq!(asked.borrow().iter().map(deleted).collect::<Vec<_>>(), [2]);
    click(cx, "space-all");
    click(cx, "space-delete");
    assert_eq!(asked.borrow().iter().map(deleted).collect::<Vec<_>>(), [2, 3]);
    click(cx, "space-all");
    assert!(view.read_with(cx, |view, _| view.ticked.is_empty()));
}

#[test]
fn each_reason_has_words() {
    let texts = ["index_is_off", "not_in_index", "failed"].map(failure);
    assert!(texts.iter().all(|text| text.contains(' ')) && texts[0] != texts[1] && texts[1] != texts[2]);
}
