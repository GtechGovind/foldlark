use std::sync::mpsc::{Sender, channel};

use backend_engine::menus::Choice as OtherChoice;
use gpui::{TestAppContext, point, px, size};

use super::{
    super::{
        layer,
        tests::{Test, folder_with},
    },
    *,
};

fn entry(label: &str, below: Vec<Entry>) -> Entry {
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
fn rows_of_others_are_one_group_at_the_end() {
    let mut menu = Menu::new(vec![vec![Row::note("menus.open")]]);
    add(&mut menu, Vec::new(), true);
    assert_eq!(names(&menu.groups[1]), [WAITING]);
    add(&mut menu, rows(&target(), "x", vec![entry("Pack", Vec::new())]), true);
    add(&mut menu, rows(&target(), "x", vec![entry("Scan", Vec::new())]), false);
    assert_eq!(menu.groups.len(), 2);
    assert_eq!(names(&menu.groups[1]), ["Pack", "Scan"]);
    assert_eq!(menu.take_pictures().len(), 2);

    let mut menu = Menu::new(vec![vec![Row::note("menus.open")]]);
    add(&mut menu, Vec::new(), true);
    add(&mut menu, Vec::new(), false);
    assert_eq!(menu.groups.len(), 1);
}

#[test]
fn a_list_in_a_list_becomes_a_part_with_a_name() {
    let deep = entry("Hash", vec![entry("One", Vec::new()), entry("Two", Vec::new())]);
    let mut blocked = entry("Last", Vec::new());
    (blocked.is_blocked, blocked.starts_group) = (true, true);
    let rows = rows(&target(), "x", vec![entry("Zip", vec![entry("Pack", Vec::new()), deep, blocked])]);
    let mut beside = rows[0].sub.clone().unwrap();
    let groups: Vec<_> = beside.groups.iter().map(|group| names(group)).collect();
    assert_eq!(groups, [vec!["Pack"], vec!["Hash", "One", "Two"], vec!["Last"]]);
    assert_eq!(beside.groups[1][0].blocked, Some(""));
    assert_eq!(beside.groups[2][0].blocked, Some(""));
    assert_eq!(beside.take_pictures().len(), 4);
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
fn others(test: &mut Test) -> Sender<Vec<Entry>> {
    let (answer, answers) = channel();
    let entries = Running::start("test", move |events, _| {
        while let Ok(entries) = answers.recv() {
            events.send((AddOn { id: "x".into(), name: "x".into() }, entries));
        }
    })
    .unwrap();
    test.cx.update(|window, cx| {
        layer::with(window, cx, |layer, _, cx| layer.others = vec![MenuLayer::add_entries(entries, target(), cx)]);
    });
    answer
}

#[gpui::test]
fn nothing_moves_when_other_programs_answer(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_resize(size(px(900.), px(920.)));
    // At the bottom of the window, where there is the least room.
    test.show(Vec::new(), folder_with(0), point(px(40.), px(910.)));
    let answer = others(&mut test);
    let before = test.sees("menus.properties").unwrap();
    assert!(before.bottom() + px(3. * 36.) < px(920.), "there is room for them: {before:?}");

    test.cx.executor().advance_clock(PATIENCE);
    test.cx.run_until_parked();
    assert!(test.sees(WAITING).is_some());
    answer.send(vec![entry("Pack", Vec::new())]).unwrap();
    test.wait("the row arrives", |test| test.sees(OTHER).is_some());
    let first = test.sees(OTHER).unwrap();
    assert!(first.top() > before.bottom());
    // Far more than there is room for.
    answer.send((0..40).map(|_| entry("More", Vec::new())).collect()).unwrap();
    drop(answer);
    test.wait("all have answered", |test| test.sees(WAITING).is_none());
    assert_eq!(test.sees("menus.properties"), Some(before));

    // The next menu knows how much room it needs, and the last row can be reached.
    test.cx.simulate_keystrokes("up enter");
    test.cx.run_until_parked();
    test.wait("the user is told", |test| !test.asked.borrow().is_empty());
}

#[test]
fn the_burner_comes_below_the_places_and_gets_the_files() {
    let files: Rc<[ItemPath]> = vec![ItemPath::from("C:/a.txt")].into();
    let place = SendPlace { name: "Desktop".into(), icon: None, path: "C:/no-such-7f3a".into() };
    for (places, before) in [(vec![place], vec!["Desktop"]), (Vec::new(), Vec::new())] {
        let menu = with_burner(places_menu(places, &files), &files);
        let all: Vec<_> = menu.groups.iter().flat_map(|group| names(group)).collect();
        assert_eq!(all, [before, vec!["menus.burn"]].concat());
        let Choice::Ask(Command::Work(FileWork::Burn(items))) = &menu.all().last().unwrap().choice else {
            panic!("it burns nothing")
        };
        assert_eq!(items[..], files[..]);
    }
}
