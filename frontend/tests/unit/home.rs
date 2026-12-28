use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use backend_core::{home::When, navigation::Place};
use backend_engine::{
    Engine,
    home::{Drive, DriveKind, DriveState, Pin, PinState, SuggestedApp, SuggestedGroup, Volume},
};
use gpui::{AppContext, Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext, point, px};
use gpui_component::Root;

use super::*;
use crate::{
    app::Command,
    menus,
    ui::{text::t, theme},
};

/// A fresh folder under the system temp folder that removes itself.
struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    fn new() -> Self {
        Self(crate::free_folder::free_folder("home-view-test"))
    }
}

/// Stands for the window, which draws the menus above the page.
struct Host(Entity<HomeView>);

impl gpui::Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};
        gpui::div().size_full().child(self.0.clone()).child(menus::layer(window, cx))
    }
}

type Commands = Rc<RefCell<Vec<Command>>>;

/// Home in a headless window, not listening to the engine, so only the test decides what it shows.
fn home<'a>(
    folder: &TestFolder,
    cx: &'a mut TestAppContext,
) -> (Entity<HomeView>, Commands, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(
            &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
            cx,
        );
        Backend::install(Engine::new(&folder.0), cx);
    });
    // The engine answers from its own threads.
    cx.executor().allow_parking();
    // The rules are loaded before Home shows anything, so tests wait for them too.
    let engine = cx.update(|cx| Backend::engine(cx).home);
    engine.watch_pins().recv_blocking().unwrap();
    let commands = Commands::default();
    let sent = commands.clone();
    let mut home = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let run: Run = Rc::new(move |command, _, _| sent.borrow_mut().push(command));
        let view = cx.new(|cx| {
            let mut view = HomeView::new(run, window, cx);
            view.stop();
            view._pins_task = Task::ready(());
            view
        });
        home = Some(view.clone());
        let page = cx.new(|_| Host(view));
        Root::new(page, window, cx)
    });
    (home.unwrap(), commands, cx)
}

/// Lets go of the database, so that the folder can be removed.
fn close(view: &Entity<HomeView>, folder: &TestFolder, cx: &mut VisualTestContext) {
    let unused = Engine::new(&folder.0);
    view.update(cx, |view, cx| {
        view.stop();
        view.engine = unused.home.clone();
        Backend::install(unused, cx);
    });
}

impl HomeView {
    fn stop(&mut self) {
        self.page_task = Task::ready(());
        self.drives_task = Some(Task::ready(()));
        self.downloads_task = Some(Task::ready(()));
        self.care_task = Task::ready(());
    }
}

fn item(path: &str, reason: Reason) -> SuggestedItem {
    SuggestedItem { path: path.into(), reason, used: Some(SystemTime::now() - Duration::from_secs(18 * 60 + 5)) }
}

fn page() -> Page {
    Page {
        files: vec![
            item(r"C:\work\plan.docx", Reason::Edited(When::Today)),
            item(r"C:\private\notes.txt", Reason::Opened(When::Yesterday)),
            item(r"C:\work\bill.pdf", Reason::OpenedOften(4)),
        ],
        folders: vec![
            item(r"C:\work", Reason::FilesUsedInside(2)),
            SuggestedItem {
                used: Some(SystemTime::now() - Duration::from_secs(3 * 24 * 60 * 60)),
                ..item(r"C:\private\deep", Reason::Opened(When::DaysAgo(3)))
            },
        ],
        apps: vec![SuggestedApp { id: "App.One".into(), name: "one".into(), reason: Reason::Opened(When::Today) }],
        together: vec![SuggestedGroup {
            project: Some(r"C:\private".into()),
            files: vec![r"C:\private\notes.txt".into(), r"C:\private\list.txt".into()],
            apps: vec![("App.One".into(), "one".into())],
            used: SystemTime::now(),
        }],
        is_complete: true,
    }
}

fn show(view: &Entity<HomeView>, page: Page, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.show_page(HomeEvent::Page(page), cx));
    cx.run_until_parked();
}

fn pin(path: &str, state: PinState) -> Pin {
    Pin { path: path.into(), kind: ItemKind::Folder, state, group: None }
}

fn names(list: &[Rc<Item>]) -> Vec<&str> {
    list.iter().map(|item| item.name.as_ref()).collect()
}

/// Lets worker threads and the window work until `done`.
fn wait(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let started = Instant::now();
    while !done(cx) {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn every_suggestion_shows_its_reason_and_opens(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.read_with(cx, |view, _| {
        let reasons: Vec<&str> = view.files.iter().map(|file| file.reason.as_ref()).collect();
        assert_eq!(reasons, ["Edited today", "Opened yesterday", "Opened on 4 of the last 30 days"]);
        assert_eq!((view.files[0].line.as_ref(), view.files[0].place.as_ref()), ("work, 18 min ago", r"C:\work"));
        let cards: Vec<_> = view.cards.iter().map(|(card, _)| card.name.as_ref()).collect();
        assert_eq!(cards, ["plan.docx", "notes.txt", "work"]);
        assert_eq!(names(&view.recent), ["bill.pdf", "deep"]);
        // The time stands in the row, so only a better reason than that is told as well.
        assert_eq!(view.recent[0].about, "Opened on 4 of the last 30 days");
        assert_eq!(view.recent[1].about, "private");
        assert_eq!(view.folders[0].reason, "2 files used in the last 7 days");
        assert_eq!((view.apps[0].reason.as_ref(), view.apps[0].letter.as_ref()), ("Used today", "O"));
    });
    for row in ["home-card-0", "home-card-2", "home-app-0", "home-recent-1"] {
        let bounds = cx.debug_bounds(row).unwrap();
        cx.simulate_click(bounds.origin + point(px(40.), px(20.)), Modifiers::default());
    }
    let sent = commands.borrow();
    assert!(matches!(&sent[0], Command::Open(files) if files[0].as_os_str() == r"C:\work\plan.docx"));
    assert!(matches!(&sent[1], Command::Go(Place::Folder(folder)) if folder.as_os_str() == r"C:\work"));
    assert!(matches!(&sent[2], Command::StartApp(id) if id == "App.One"));
    assert!(matches!(&sent[3], Command::Go(Place::Folder(folder)) if folder.as_os_str() == r"C:\private\deep"));
    close(&view, &folder, cx);
}

#[gpui::test]
fn the_keyboard_reaches_and_opens_the_first_item(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    // Tab goes over the three cards to the first app, and Enter starts it.
    cx.simulate_keystrokes("tab tab tab tab enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    assert!(matches!(&commands.borrow()[..], [Command::StartApp(id)] if id == "App.One"));
    // Shift+F10 opens its menu, whose last line is "Never suggest this app".
    cx.simulate_keystrokes("shift-f10");
    cx.simulate_keystrokes("up enter");
    view.update(cx, |view, _| {
        view.stop();
        assert!(view.apps.is_empty());
        assert_eq!(view.hidden[0].0, Never::App("App.One".into()));
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn what_is_hidden_leaves_at_once_and_undo_takes_the_rule_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let engine = cx.update(|_, cx| Backend::engine(cx).home);
    let rules = [
        (Never::Item(r"C:\work\plan.docx".into()), vec!["notes.txt", "bill.pdf"], vec!["work", "deep"]),
        (Never::Folder(r"C:\private".into()), vec!["plan.docx", "bill.pdf"], vec!["work"]),
        (Never::FileType("pdf".into()), vec!["plan.docx", "notes.txt"], vec!["work", "deep"]),
    ];
    for (rule, files, folders) in rules {
        show(&view, page(), cx);
        view.update(cx, |view, cx| {
            view.never_suggest(rule.clone(), "it".into(), cx);
            // Still in the same step: no frame can be drawn before this.
            assert_eq!((names(&view.files), names(&view.folders)), (files, folders));
            assert_eq!(view.hidden.len(), 1);
            view.stop();
        });
        assert_eq!(engine.never_rules(), std::slice::from_ref(&rule));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.message.as_ref().unwrap().undo == Some(rule.clone())));
        view.update(cx, |view, cx| {
            view.suggest_again(&rule, cx);
            view.stop();
            assert!(view.message.is_none() && view.hidden.is_empty());
        });
        assert_eq!(engine.never_rules(), []);
    }
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_hidden_file_stays_away_when_the_page_is_ranked_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let file = folder.0.join("a.txt");
    fs::write(&file, "test").unwrap();
    let (view, _, cx) = home(&folder, cx);
    cx.update(|_, cx| Backend::engine(cx).home.opened(&file, false));
    let shows =
        |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.files.iter().any(|item| item.path == file));
    wait(cx, |cx| {
        view.update(cx, |view, cx| view.refresh(cx));
        wait(cx, |cx| view.read_with(cx, |view, _| view.opening.is_none()));
        shows(cx)
    });
    view.update(cx, |view, cx| {
        view.never_suggest(Never::Item(file.clone()), "it".into(), cx);
        view.is_complete = false;
    });
    wait(cx, |cx| {
        assert!(!shows(cx));
        view.read_with(cx, |view, _| view.is_complete)
    });
    assert!(!shows(cx));
    close(&view, &folder, cx);
}

#[gpui::test]
fn the_first_day_shows_a_hint_and_only_when_it_is_sure(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, Page::default(), cx);
    assert!(cx.debug_bounds("home-first").is_none());
    show(&view, Page { is_complete: true, ..Page::default() }, cx);
    assert!(cx.debug_bounds("home-first").is_some());
    // Coming back to Home ranks again. The hint must not blink meanwhile.
    show(&view, Page::default(), cx);
    assert!(cx.debug_bounds("home-first").is_some());
    show(&view, page(), cx);
    assert!(cx.debug_bounds("home-first").is_none());
    close(&view, &folder, cx);
}

#[gpui::test]
fn what_is_switched_off_leaves_its_place_to_the_other(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    let mut set = |cards, apps, recent, most| {
        cx.update(|_, cx| {
            let settings = Backend::engine(cx).settings;
            settings.change(|settings| {
                (settings.home_continue, settings.home_apps, settings.home_recent) = (cards, apps, recent);
                settings.recent_files = most;
            })
        })
        .unwrap();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let app = cx.debug_bounds("home-app-0").is_some();
        view.read_with(cx, |view, _| (view.cards.len(), app, view.recent.len()))
    };
    assert_eq!(set(false, true, true, 8), (0, true, 5));
    assert_eq!(set(false, true, true, 4), (0, true, 4));
    assert_eq!(set(true, false, false, 8), (3, false, 0));
    assert_eq!(set(true, true, true, 8), (3, true, 2));
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_card_keeps_its_look_inside_when_the_page_is_ranked_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    let covers = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.cards.iter().map(|(_, cover)| cover.entity_id()).collect::<Vec<_>>())
    };
    let before = covers(cx);
    let mut again = page();
    again.files.swap(0, 1);
    show(&view, again, cx);
    assert_eq!(covers(cx), [before[1], before[0], before[2]]);
    close(&view, &folder, cx);
}

#[gpui::test]
fn placeholders_come_only_when_it_takes_a_while(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    assert!(cx.debug_bounds("home-waiting").is_none());
    cx.executor().advance_clock(SLOW);
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-waiting").is_some());
    show(&view, page(), cx);
    assert!(cx.debug_bounds("home-waiting").is_none());
    close(&view, &folder, cx);
}

#[gpui::test]
fn unreadable_choices_show_an_error_and_no_suggestion(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| view.show_page(HomeEvent::Failed("damaged"), cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-problem").is_some());
    view.read_with(cx, |view, _| assert!(view.files.is_empty() && view.apps.is_empty() && view.is_unreadable));
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_pinned_item_is_not_suggested_as_well(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| {
        view.show_pins(vec![pin(r"C:\work", PinState::Ready)], cx);
        view.stop();
        assert_eq!(names(&view.folders), ["deep"]);
        assert_eq!(view.cards[2].0.name, "deep");
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_drive_that_answers_later_does_not_move_the_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let drive = |letter: &str, state| Drive { root: letter.into(), kind: DriveKind::Network, state };
    let unknown = |letter: &str| Drive { kind: DriveKind::Unknown, ..drive(letter, DriveState::Waiting) };
    let bounds = |cx: &mut VisualTestContext| cx.debug_bounds("home-drive-1").unwrap();
    show(&view, Page { is_complete: true, ..Page::default() }, cx);
    view.update(cx, |view, cx| {
        view.stop();
        view.drives.clear();
        // The kind is known a moment later, long before a slow drive answers.
        view.show_drive(unknown(r"Z:\"), cx);
        view.show_drive(drive(r"Z:\", DriveState::Waiting), cx);
        view.show_drive(drive(r"Y:\", DriveState::Waiting), cx);
    });
    cx.run_until_parked();
    let before = bounds(cx);
    view.update(cx, |view, cx| view.show_drive(drive(r"Y:\", DriveState::NotAnswering), cx));
    cx.run_until_parked();
    assert_eq!(bounds(cx), before);
    view.update(cx, |view, cx| {
        // Asking again keeps the last answer on screen.
        view.show_drive(drive(r"Y:\", DriveState::Waiting), cx);
        let rows: Vec<_> = view.drives.iter().map(|row| (row.name.as_ref(), row.space.as_ref())).collect();
        assert_eq!(rows, [("Network drive (Y:)", "Not answering"), ("Network drive (Z:)", "Checking…")]);
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn another_language_reaches_every_line(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    view.update(cx, |view, cx| {
        view.drives.clear();
        let state = DriveState::NotAnswering;
        view.show_drive(Drive { root: r"Y:\".into(), kind: DriveKind::Network, state }, cx);
    });
    cx.update(|_, cx| language::set(Language::German, cx));
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let space = view.read_with(cx, |view, _| view.drives[0].space.clone());
    assert!(space == t("home.drive.silent") && space != "Not answering");
    // The other lines are asked for again, and here nothing was used yet.
    wait(cx, |cx| view.read_with(cx, |view, _| view.files.is_empty()));
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_drive_shows_what_is_wrong_and_can_be_ejected(cx: &mut TestAppContext) {
    use backend_engine::{
        drives::{Space, Volume},
        eject::{Care, Condition},
    };
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    let volume = Volume { name: "Stick".into(), space: Space { free: 1, total: 4 }, file_system: "NTFS".into() };
    let drive =
        |root: &str| Drive { root: root.into(), kind: DriveKind::Removable, state: DriveState::Ready(volume.clone()) };
    let care = |root: &str, can_eject, health| Care { root: root.into(), can_eject, protection: None, health };
    view.update(cx, |view, cx| {
        view.show_drives(vec![drive(r"Y:\"), drive(r"Z:\")], cx);
        view.care_task = Task::ready(());
        view.show_care(
            vec![care(r"Y:\", true, Some(Condition::Failing)), care(r"Z:\", false, Some(Condition::Good))],
            cx,
        );
        let said: Vec<_> = view.drives.iter().map(|row| view.care_of(row)).collect();
        assert_eq!(said, [(Some("home.drive.bad"), true), (None, false)]);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-drive-1").is_some());
    cx.simulate_resize(gpui::size(px(1000.), px(1400.)));
    cx.run_until_parked();
    let card = cx.debug_bounds("home-drive-0").unwrap();
    cx.simulate_click(point(card.right() - px(30.), card.center().y), Modifiers::default());
    cx.run_until_parked();
    assert!(matches!(&commands.borrow()[..], [Command::Eject(root)] if root == Path::new(r"Y:\")));
    view.update(cx, |view, cx| view.show_drives(vec![drive(r"Z:\")], cx));
    view.read_with(cx, |view, _| assert_eq!(view.drives.len(), 1));
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_download_goes_to_its_folder_in_one_click_but_never_while_it_runs(cx: &mut TestAppContext) {
    use crate::app::FileWork;
    use backend_engine::shelf::Download;
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    let download = |name: &str, is_running| Download {
        path: PathBuf::from(r"C:\Downloads").join(name),
        name: name.into(),
        size: 2048,
        came: SystemTime::now(),
        site: Some("site.test".into()),
        is_running,
        to: (!is_running).then(|| r"C:\Pictures".into()),
    };
    view.update(cx, |view, cx| view.show_downloads(vec![download("a.jpg", false), download("b.jpg", true)], cx));
    cx.run_until_parked();
    let (done, running) = (cx.debug_bounds("home-download-0").unwrap(), cx.debug_bounds("home-download-1").unwrap());
    // Beside the first is its button, and the other one has the whole width.
    assert!(done.right() + px(60.) < running.right());
    cx.simulate_click(point(done.right() + px(30.), done.center().y), Modifiers::default());
    cx.simulate_click(point(running.right() - px(10.), running.center().y), Modifiers::default());
    cx.run_until_parked();
    let sent = commands.borrow();
    assert!(matches!(&sent[0], Command::Work(FileWork::Move { items, to })
        if items[0].ends_with("a.jpg") && to == Path::new(r"C:\Pictures")));
    assert!(matches!(&sent[1], Command::Reveal(path) if path.ends_with("b.jpg")));
    drop(sent);
    close(&view, &folder, cx);
}

#[gpui::test]
fn drives_and_downloads_can_be_switched_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    let mut set = |is_on| {
        cx.update(|_, cx| {
            let settings = Backend::engine(cx).settings;
            settings.change(|settings| (settings.home_downloads, settings.home_drives) = (is_on, is_on))
        })
        .unwrap();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        view.read_with(cx, |view, _| (view.drives_task.is_some(), view.downloads_task.is_some()))
    };
    assert_eq!(set(false), (false, false));
    assert_eq!(set(true), (true, true));
    close(&view, &folder, cx);
}

#[gpui::test]
fn everything_fits_a_narrow_pane(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, _, cx) = home(&folder, cx);
    show(&view, page(), cx);
    for (width, in_line) in [(1180., 3), (560., 2), (300., 1)] {
        cx.simulate_resize(gpui::size(px(width), px(900.)));
        cx.run_until_parked();
        let cards = ["home-card-0", "home-card-1", "home-card-2"].map(|card| cx.debug_bounds(card).unwrap());
        assert_eq!(cards.iter().filter(|card| card.top() == cards[0].top()).count(), in_line, "{width}");
        // One alone in the last line is as wide as those above.
        assert!((cards[2].size.width - cards[0].size.width).abs() < px(1.), "{width}");
        assert!(cards.iter().all(|card| card.right() <= px(width)), "{width}");
        assert!(cx.debug_bounds("home-recent-0").unwrap().right() <= px(width));
    }
    close(&view, &folder, cx);
}

#[test]
fn every_text_used_here_is_in_the_language_file() {
    let source = [
        include_str!("../../src/home/mod.rs"),
        include_str!("../../src/home/choices.rs"),
        include_str!("../../src/home/downloads.rs"),
        include_str!("../../src/home/draw.rs"),
        include_str!("../../src/home/drives.rs"),
        include_str!("../../src/home/menu.rs"),
        include_str!("../../src/home/message.rs"),
        include_str!("../../src/home/parts.rs"),
        include_str!("../../src/home/words.rs"),
    ]
    .concat();
    let keys: Vec<&'static str> =
        source.split('"').filter(|text| text.starts_with("home.")).map(|key| &*key.to_owned().leak()).collect();
    assert!(keys.len() > 40);
    for key in keys {
        assert_ne!(t(key), key, "{key} has no text");
    }
}

#[gpui::test]
fn one_click_opens_all_that_was_used_together(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    show(&view, page(), cx);
    let group = cx.debug_bounds("home-group-0").unwrap();
    cx.simulate_click(group.center(), Default::default());
    cx.run_until_parked();
    {
        let sent = commands.borrow();
        assert!(matches!(&sent[0], Command::Open(files) if files.len() == 2));
        assert!(matches!(&sent[1], Command::StartApp(app) if app == "App.One"));
    }
    // It goes with a folder that is hidden, and with its switch.
    let change = |on: bool, cx: &mut VisualTestContext| {
        cx.update(|_, cx| Backend::engine(cx).settings.change(|now| now.home_together = on)).unwrap();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.debug_bounds("home-group-0").is_some()
    };
    assert!(!change(false, cx));
    assert!(change(true, cx));
    view.update(cx, |view, cx| {
        view.never_suggest(Never::App("App.One".into()), "one".into(), cx);
        assert!(view.groups.is_empty());
    });
    close(&view, &folder, cx);
}

#[gpui::test]
fn a_plugged_in_drive_shows_what_is_new_on_it_until_it_is_gone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (view, commands, cx) = home(&folder, cx);
    let root = folder.0.join("card");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("photo.jpg"), "x").unwrap();
    let drive = |kind| Drive {
        root: root.clone(),
        kind,
        state: DriveState::Ready(Volume { name: "Card".into(), file_system: String::new(), space: Default::default() }),
    };
    // A drive that is built in is not news.
    view.update(cx, |view, cx| view.drives_changed(&[drive(DriveKind::Fixed)], cx));
    assert!(view.read_with(cx, |view, _| view.devices.is_empty()));
    view.update(cx, |view, cx| view.drives_changed(&[drive(DriveKind::Removable)], cx));
    wait(cx, |cx| cx.debug_bounds("home-device-0").is_some());
    let row = cx.debug_bounds("home-device-0").unwrap();
    cx.simulate_click(row.center(), Default::default());
    cx.run_until_parked();
    assert!(matches!(&commands.borrow()[0], Command::Open(files) if files[0].ends_with("photo.jpg")));
    view.update(cx, |view, cx| view.drives_changed(&[], cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-device-0").is_none());
    close(&view, &folder, cx);
}
