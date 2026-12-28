use std::sync::mpsc::{Sender, channel};

use backend_core::actions::Situation;
use backend_engine::menus::{Choice as OtherChoice, Image};
use gpui::{TestAppContext, point, px, size};

use super::{
    super::{
        layer,
        levels::MORE,
        levels::{NOTHING, WAITING},
        tests::{Test, folder_with},
    },
    *,
};

pub fn entry(label: &str, below: Vec<Entry>) -> Entry {
    let choice = OtherChoice::Verb { key: "none".into(), verb: label.into() };
    let icon = Some(Image { width: 1, height: 1, rgba: vec![1, 2, 3, 255] });
    Entry { label: label.into(), icon, is_blocked: false, is_checked: false, starts_group: false, below, choice }
}

fn target() -> Rc<Target> {
    Rc::new(Target { folder: "C:/no-such-7f3a".into(), items: Vec::new(), is_drop: false })
}

fn names(group: &[Row]) -> Vec<&str> {
    group.iter().map(|row| row.name.as_deref().unwrap_or(row.label)).collect()
}

#[test]
fn a_list_of_another_program_keeps_its_groups_and_icons() {
    let mut blocked = entry("Last", Vec::new());
    (blocked.is_blocked, blocked.starts_group) = (true, true);
    let zip = entry("Zip", vec![entry("Pack", Vec::new()), blocked]);
    let rows = rows(&target(), "x", vec![zip, entry("Scan", Vec::new())], gpui::black().into());
    assert_eq!((names(&rows), rows[0].id()), (vec!["Zip", "Scan"], "x/Zip"));
    let mut beside = rows[0].sub.clone().unwrap();
    let groups: Vec<_> = beside.groups.iter().map(|group| names(group)).collect();
    assert_eq!(groups, [["Pack"], ["Last"]]);
    assert_eq!(beside.groups[1][0].blocked, Some(""));
    assert_eq!(beside.take_pictures().len(), 2);
}

#[test]
fn only_real_files_are_asked_about() {
    let request = |place: Place, items: Vec<ItemPath>| Request {
        items: items.into(),
        place,
        now: folder_with(1),
        is_folder: false,
        shown: Default::default(),
        position: Default::default(),
        run: Rc::new(|_, _, _| {}),
    };
    let folder = || Place::Folder("C:/a".into());
    let asked = |request| target_of(request).map(|target| target.folder);
    assert_eq!(asked(request(folder(), vec![])), Some("C:/a".into()));
    assert_eq!(asked(request(folder(), vec!["C:/a/deep/b.txt".into()])), Some("C:/a/deep".into()));
    assert_eq!(asked(request(Place::Home, vec![r"D:\".into()])), Some(r"D:\".into()));
    assert_eq!(asked(request(Place::Folder(r"\\.\@Office\a".into()), vec![])), None);
    assert_eq!(asked(request(Place::RecycleBin, vec!["C:/a/b".into()])), None);
    assert_eq!(asked(request(Place::Home, vec![])), None);
    assert_eq!(asked(request(folder(), vec!["C:/a/b".into(); MOST_ITEMS + 1])), None);
}

fn target_of(request: Request) -> Option<Target> {
    super::target(&request)
}

/// Lets the test say what other programs answer.
pub fn others(test: &mut Test, is_cloud: bool) -> Sender<Vec<Entry>> {
    let (answer, answers) = channel();
    let entries = Running::start("test", move |events, _| {
        while let Ok(entries) = answers.recv() {
            events.send((AddOn { id: "x".into(), name: "x".into(), is_cloud }, entries));
        }
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, _, cx| {
            layer.others = vec![MenuLayer::add_entries(entries, target(), cx)];
            // The real ones may have answered already.
            (layer.plain.is_waiting, layer.plain.levels.others) = (true, Some(Vec::new()));
            layer.refresh(cx);
        });
    });
    answer
}

#[gpui::test]
fn nothing_moves_when_other_programs_answer(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(900.), px(700.)));
    // At the bottom of the window, where there is the least room.
    test.show(Vec::new(), folder_with(0), point(px(40.), px(690.)));
    let answer = others(&mut test, false);
    let before = test.sees(OTHERS).expect("the row is there at once");
    test.cx.simulate_keystrokes("up right");
    let waits = test.sees(WAITING).expect("the menu beside is open");
    answer.send(vec![entry("Pack", Vec::new())]).unwrap();
    test.wait("the row arrives", |test| test.sees(OTHER).is_some());
    assert_eq!(test.sees(OTHER).unwrap(), waits, "it takes the place of the note");
    // Far more than there is room for.
    answer.send((0..40).map(|_| entry("More", Vec::new())).collect()).unwrap();
    drop(answer);
    test.wait("all have answered", |test| test.sees(WAITING).is_none());
    assert_eq!(test.sees(OTHERS), Some(before));

    // The last row can be reached.
    test.cx.simulate_keystrokes("up enter");
    test.cx.run_until_parked();
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
}

#[gpui::test]
fn when_nothing_comes_the_menu_says_so(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    let answer = others(&mut test, false);
    test.sees(OTHERS).expect("the row is there at once");
    test.cx.simulate_keystrokes("up right");
    assert!(test.sees(WAITING).is_some());
    drop(answer);
    test.wait("all have answered", |test| test.sees(NOTHING).is_some());
}

#[gpui::test]
fn an_entry_that_was_put_on_the_first_level_waits_there(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.update(|_, cx| {
        let mut edit = backend_core::settings::MenuEdit { kind: "background".into(), ..Default::default() };
        edit.raise("x/Pack", true, false);
        crate::app::change_settings(|settings| settings.set_menu(edit), cx);
    });
    test.show(Vec::new(), folder_with(0), point(px(40.), px(40.)));
    let answer = others(&mut test, false);
    let (row, below) = (test.sees(OTHER).unwrap(), test.sees("menus.properties").unwrap());
    let is_free = |test: &mut Test| {
        test.cx.update(|window, cx| {
            let mut is_free = false;
            layer::with(window, cx, |layer, _, _| {
                let open = layer.open.as_ref().unwrap();
                is_free = open.menu.all().any(|row| row.id() == "x/Pack" && row.blocked.is_none());
            });
            is_free
        })
    };
    assert!(!is_free(&mut test));
    answer.send(vec![entry("Pack", Vec::new())]).unwrap();
    test.wait("it comes", is_free);
    assert_eq!((test.sees(OTHER), test.sees("menus.properties")), (Some(row), Some(below)));
}

#[test]
fn the_burner_comes_below_the_places_and_gets_the_files() {
    let files: Rc<[ItemPath]> = vec![ItemPath::from("C:/a.txt")].into();
    let place = SendPlace { name: "Desktop".into(), icon: None, path: "C:/no-such-7f3a".into() };
    for (places, before) in [(vec![place], vec!["Desktop"]), (Vec::new(), Vec::new())] {
        let menu = with_burner(places_menu(places, &files, gpui::black().into()), &files);
        let all: Vec<_> = menu.groups.iter().flat_map(|group| names(group)).collect();
        assert_eq!(all, [before, vec!["menus.burn"]].concat());
        let Choice::Ask(Command::Work(FileWork::Burn(items))) = &menu.all().last().unwrap().choice else {
            panic!("it burns nothing")
        };
        assert_eq!(items[..], files[..]);
    }
}

#[test]
fn rows_that_nobody_would_fill_are_left_out() {
    let left = |can_ask, has_others| {
        let first = Menu::new(vec![vec![Row::note("menus.properties"), send_to()]]);
        let mut levels = Levels { first, more: vec![vec![cloud_service()]], others: None };
        leave_out(&mut levels, can_ask, has_others);
        levels.all().map(|row| row.label).collect::<Vec<_>>()
    };
    assert_eq!(left(true, true), ["menus.properties", SEND_TO, CLOUD]);
    assert_eq!(left(true, false), ["menus.properties", SEND_TO]);
    assert_eq!(left(false, false), ["menus.properties"]);
}

#[gpui::test]
fn the_entries_of_the_cloud_service_come_last_below_a_name_of_their_own(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(900.), px(800.)));
    let file: ItemPath = "C:/a/b.txt".into();
    let now = Situation { in_cloud: true, ..folder_with(1) };
    test.show(vec![file.clone()], now, point(px(40.), px(20.)));
    test.wait("the menu opens", |test| test.sees(MORE).is_some());
    let beside = |test: &mut Test| {
        let mut names = Vec::new();
        test.cx.update(|window, cx| {
            layer::with(window, cx, |layer, _, _| {
                let more = layer.open.as_ref().and_then(|open| open.menu.all().find(|row| row.label == MORE)).unwrap();
                let name = |row: &Row| row.name.clone().map_or(row.label.to_owned(), |name| name.to_string());
                let all = more.sub.as_ref().unwrap().all();
                let cloud =
                    all.filter(|row| row.label == CLOUD).flat_map(|row| row.sub.as_ref().unwrap().all().map(name));
                names = std::iter::once(CLOUD.to_owned()).chain(cloud).collect();
            });
        });
        names
    };
    let answer = others(&mut test, true);
    let service = entry("Drive", vec![entry("Copy a share link", Vec::new()), entry("Version history", Vec::new())]);
    answer.send(vec![service]).unwrap();
    drop(answer);
    test.wait("they arrive", |test| beside(test).contains(&"Drive".into()));
    assert_eq!(beside(&mut test), [CLOUD, "Drive"]);
    assert!(test.sees(OTHER).is_none(), "they are not below the rest as well");

    // A service without an add-on.
    test.cx.simulate_keystrokes("escape");
    test.show(vec![file], now, point(px(40.), px(20.)));
    test.wait("the next menu opens", |test| test.sees(MORE).is_some());
    drop(others(&mut test, true));
    test.wait("nothing comes", |test| beside(test) == [CLOUD, "menus.cloud_service.none"]);
}
