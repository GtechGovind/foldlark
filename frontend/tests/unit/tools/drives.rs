use std::{cell::RefCell, path::PathBuf, rc::Rc};

use backend_core::settings::Settings;
use backend_engine::{Engine, drives::Space, eject::Condition};
use gpui::{AppContext, Modifiers, TestAppContext, point, px as pixels, size as area};
use gpui_component::Root;

use super::*;
use crate::ui::theme;

fn drive(root: &str, kind: DriveKind, state: DriveState) -> Drive {
    Drive { root: root.into(), kind, state }
}

fn ready(free: u64, total: u64) -> DriveState {
    DriveState::Ready(Volume { name: "Photos".into(), file_system: "exFAT".into(), space: Space { free, total } })
}

#[test]
fn a_drive_says_its_type_and_space_or_what_is_wrong() {
    let stick = drive(r"Y:\", DriveKind::Removable, ready(1 << 30, 4 << 30));
    assert_eq!(facts(&stick), "USB drive, exFAT, 1.0 GB free of 4.0 GB");
    assert_eq!(used(&stick), Some(0.75));
    let empty = drive(r"Y:\", DriveKind::Fixed, ready(0, 0));
    assert_eq!(used(&empty), None);
    let silent = drive(r"Z:\", DriveKind::Network, DriveState::NotAnswering);
    assert_eq!(facts(&silent), "Network drive, Not answering");
}

#[gpui::test]
fn drives_open_eject_and_warn(cx: &mut TestAppContext) {
    let data = std::env::temp_dir().join(format!("frontend-drives-{}", std::process::id()));
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        Backend::install(Engine::new(&data), cx);
        theme::apply(&Settings::default(), cx);
    });
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let run: Run = Rc::new(move |command, _, _| seen.borrow_mut().push(command));
    let mut made = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut view = DrivesView::new(run, cx);
            // Only the test decides what it shows.
            view._drives = Task::ready(());
            view._mounted = Task::ready(());
            view
        });
        made = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = made.unwrap();
    cx.simulate_resize(area(pixels(900.), pixels(900.)));
    view.update(cx, |view, cx| {
        view.folders = vec![r"C:\Users\someone\Desktop".into()];
        view.show(vec![drive(r"Y:\", DriveKind::Removable, ready(1, 4))], cx);
        view.asking = Task::ready(());
        view.care =
            vec![Care { root: r"Y:\".into(), can_eject: true, protection: None, health: Some(Condition::Problem) }];
    });
    cx.run_until_parked();
    let click = |cx: &mut gpui::VisualTestContext, at| {
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    let row = cx.debug_bounds("pc-drive-0").unwrap();
    click(cx, row.center());
    click(cx, point(row.right() + pixels(26.), row.center().y));
    let folder = cx.debug_bounds("my-folder-0").unwrap();
    click(cx, folder.center());
    let root = PathBuf::from(r"Y:\");
    let asked = asked.borrow();
    assert!(matches!(&asked[0], Command::Go(Place::Folder(folder)) if *folder == root));
    assert!(matches!(&asked[1], Command::Eject(ejected) if *ejected == root));
    assert!(matches!(&asked[2], Command::Go(Place::Folder(folder)) if folder.ends_with("Desktop")));
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_menu_has_only_what_works_on_that_drive() {
    use backend_engine::bitlocker::Protection::{Off, On};
    let fixed = drive(r"Y:\", DriveKind::Fixed, ready(1, 4));
    assert_eq!(tools(&fixed, Some(On)), Tools::AllAndLock);
    assert_eq!(tools(&fixed, Some(Off)), Tools::All);
    assert_eq!(tools(&drive(r"Y:\", DriveKind::Network, ready(1, 4)), Some(On)), Tools::None);
    // It has no letter of its own, and the tools would take the drive around it.
    assert_eq!(tools(&drive(r"Y:\Data\", DriveKind::Fixed, ready(1, 4)), Some(On)), Tools::None);
}
