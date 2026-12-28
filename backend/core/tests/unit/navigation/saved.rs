use super::*;
use crate::navigation::{Place, Tabs};

fn folder(path: &str) -> Place {
    Place::Folder(path.into())
}

/// Two tabs: a pinned one that went from A to B and back, and a split one.
fn tabs() -> Tabs {
    let mut tabs = Tabs::new(folder(r"C:\A"));
    let first = tabs.active().unwrap().id();
    let history = tabs.active_mut().unwrap().panes.active_mut();
    history.leave(120., SavedSelection { names: vec!["x.txt".into()], focused: Some("x.txt".into()) });
    history.go(folder(r"C:\A\B"));
    history.back();
    tabs.set_pinned(first, true);
    tabs.open(folder(r"D:\"), true);
    let panes = &mut tabs.active_mut().unwrap().panes;
    panes.toggle_split();
    panes.switch_side();
    panes.active_mut().go(Place::RecycleBin);
    tabs
}

fn window(tabs: &Tabs, active: usize) -> SavedWindow {
    let place = Some(WindowPlace { left: -5, top: 9, width: 800, height: 600, maximized: true });
    SavedWindow { place, tabs: tabs.all().iter().map(|tab| tab.save()).collect(), active, workspace: None }
}

#[test]
fn a_window_comes_back_as_it_was() {
    let session = SavedSession { windows: vec![window(&tabs(), 1)], closed: Vec::new() };
    let read = SavedSession::read(&session.write().unwrap()).unwrap();
    assert_eq!(read, session);
    let window = read.windows.into_iter().next().unwrap();
    let mut back = Tabs::restore(window.tabs, window.active).unwrap();
    let first = &back.all()[0];
    assert!(first.is_pinned());
    let visit = first.panes.active().current();
    assert_eq!((visit.scroll, visit.selection.names.len()), (120., 1));
    assert_eq!(first.panes.active().beside(true), Some(&folder(r"C:\A\B")));
    // The split tab is in front, with the right side active.
    let panes = &mut back.active_mut().unwrap().panes;
    assert!(panes.is_split());
    assert_eq!(panes.active().current().place, Place::RecycleBin);
    assert!(panes.active_mut().back());
    assert_eq!(panes.active().current().place, folder(r"D:\"));
}

#[test]
fn what_makes_no_sense_is_left_out() {
    for text in ["", "{", "\u{0}", "7"] {
        assert!(SavedSession::read(text.as_bytes()).is_none(), "{text:?}");
    }
    let odd = r#"{ "windows": [
        { "tabs": [
            { "panes": [{ "visits": [{ "place": "somewhere_new" }, { "place": { "folder": "C:\\A" } }], "current": 99 }] },
            { "panes": [{ "visits": [{ "place": { "folder": "relative" } }] }] },
            { "panes": [] }, 3, {}
        ], "active": 99, "new_field": 1 },
        { "tabs": [] }, "no window"
    ] }"#;
    let read = SavedSession::read(odd.as_bytes()).unwrap();
    assert_eq!(read.windows.len(), 1);
    let window = read.windows.into_iter().next().unwrap();
    assert_eq!(window.tabs.len(), 1);
    let tabs = Tabs::restore(window.tabs, window.active).unwrap();
    assert_eq!(tabs.active().unwrap().panes.active().current().place, folder(r"C:\A"));
    assert!(Tabs::restore(Vec::new(), 0).is_none());
}

#[test]
fn a_name_that_is_no_text_survives() {
    let path: ItemPath = OsString::from_wide(&[67, 58, 92, 0xD800, 65]).into();
    let tabs = Tabs::new(Place::Folder(path.clone()));
    let session = SavedSession { windows: vec![window(&tabs, 0)], closed: Vec::new() };
    let read = SavedSession::read(&session.write().unwrap()).unwrap();
    assert_eq!(read.windows[0].tabs[0].panes[0].visits[0].place, Place::Folder(path));
}

#[test]
fn only_the_newest_closed_tabs_are_kept_and_the_front_one_is_the_newest() {
    let mut session = SavedSession { windows: vec![window(&tabs(), 0)], closed: Vec::new() };
    session.add_closed(SavedTab::default(), 0);
    assert!(session.closed.is_empty(), "there is nothing to bring back in it");
    for number in 0..30 {
        session.add_closed(Tabs::new(folder(&format!(r"C:\{number}"))).active().unwrap().save(), number);
    }
    assert_eq!((session.closed.len(), session.closed[0].at), (MOST_CLOSED, 5));
    session.close_all();
    assert!(session.windows.is_empty());
    assert!(session.closed.last().unwrap().tab.pinned);
    assert_eq!((session.closed.len(), session.closed.last().unwrap().at), (MOST_CLOSED, 0));
}

#[test]
fn long_histories_and_large_selections_are_shortened() {
    let mut tabs = Tabs::new(folder(r"C:\0"));
    let history = tabs.active_mut().unwrap().panes.active_mut();
    for number in 1..100 {
        history.go(folder(&format!(r"C:\{number}")));
    }
    (0..50).for_each(|_| _ = history.back());
    let names = (0..MOST_SELECTED + 1).map(|name| name.to_string()).collect();
    history.leave(7., SavedSelection { names, focused: Some("3".into()) });
    let saved = history.save();
    assert_eq!((saved.visits.len(), saved.current), (2 * MOST_STEPS + 1, MOST_STEPS));
    let visit = &saved.visits[saved.current];
    assert_eq!((&visit.place, visit.scroll), (&folder(r"C:\49"), 7.));
    assert_eq!((visit.selection.names.len(), visit.selection.focused.as_deref()), (0, Some("3")));
}

#[test]
fn lists_and_pages_come_back_as_they_were() {
    use crate::{
        navigation::{Place, Tool},
        organise::{ListId, Listed, LookFor},
    };
    let folder = |name: &str| ItemPath::from(format!(r"C:\{name}"));
    let odd = ItemPath::from(OsString::from_wide(&[67, 58, 92, 0xd800]));
    let places = [
        Place::List(Listed::Saved(ListId(7))),
        Place::List(Listed::Found(LookFor { words: "report".into(), folder: Some(odd.clone()) })),
        Place::List(Listed::Found(LookFor { words: "report".into(), folder: None })),
        Place::Tool(Tool::Duplicates(odd)),
        Place::Tool(Tool::Compare(folder("a"), folder("b"))),
        Place::Tool(Tool::Sync(folder("a"), folder("b"))),
        Place::Tool(Tool::Files(folder("a"), folder("b"))),
    ];
    for place in places {
        let text = serde_json::to_string(&place).unwrap();
        assert_eq!(serde_json::from_str::<Place>(&text).unwrap(), place, "{text}");
    }
    assert!(serde_json::from_str::<Place>(r#"{"tool":{"duplicates":"a"}}"#).is_err());
}
