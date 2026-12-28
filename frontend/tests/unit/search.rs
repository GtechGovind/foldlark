use std::{cell::RefCell, fs, path::PathBuf, time::Duration};

use backend_core::{
    actions::ActionId,
    navigation::Place,
    organise::{Listed, LookFor},
};
use backend_engine::{
    Engine, Running,
    search::{Answer, Pixels as IconPixels},
};
use gpui::{
    IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div, point,
    prelude::*,
};
use gpui_component::Root;

use super::*;
use crate::{
    app::Command,
    ui::{text::t_with, theme},
};

/// A folder of our own with a few files, and one more for the engine's data.
struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder = crate::free_folder::free_folder(&format!("palette-{name}"));
        fs::create_dir_all(folder.join("disk/inner")).unwrap();
        fs::create_dir_all(folder.join("data")).unwrap();
        for file in ["zqreport.txt", "old zqreport.txt", "zqzebra.png", "inner/zqreport 2.txt"] {
            fs::write(folder.join("disk").join(file), "text").unwrap();
        }
        Self(folder)
    }

    fn disk(&self) -> PathBuf {
        self.0.join("disk")
    }
}

/// Stands for the window: something that has the keyboard, with the box over it.
struct Host {
    focus: FocusHandle,
    palette: Entity<Palette>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus).child(self.palette.clone())
    }
}

struct Test<'a> {
    folder: TestFolder,
    palette: Entity<Palette>,
    focus: FocusHandle,
    asked: Rc<RefCell<Vec<Command>>>,
    cx: &'a mut VisualTestContext,
}

/// Opens the box over the test folder. No index is started, so nothing else on the disk is read.
fn open<'a>(name: &str, cx: &'a mut TestAppContext) -> Test<'a> {
    let folder = TestFolder::new(name);
    let asked = Rc::new(RefCell::new(Vec::new()));
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(
            &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
            cx,
        );
        Backend::install(Engine::new(&folder.0.join("data")), cx);
    });
    let (sent, mut host) = (asked.clone(), None);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let run: Run = Rc::new(move |command, _, _| sent.borrow_mut().push(command));
            Host { focus: cx.focus_handle(), palette: cx.new(|cx| Palette::new(run, window, cx)) }
        });
        host = Some(view.clone());
        Root::new(view, window, cx)
    });
    let host = host.unwrap();
    let (focus, palette) = cx.read(|cx| (host.read(cx).focus.clone(), host.read(cx).palette.clone()));
    let mut test = Test { folder, palette, focus, asked, cx };
    test.cx.update(|window, cx| test.focus.focus(window, cx));
    test.show();
    test
}

impl Test<'_> {
    fn show(&mut self) {
        let (folder, now) = (self.folder.disk(), Situation { in_folder: true, ..Situation::default() });
        self.cx.update(|window, cx| self.palette.update(cx, |this, cx| this.show(Some(folder), now, window, cx)));
        self.cx.run_until_parked();
    }

    fn read<T>(&self, read: impl FnOnce(&Palette) -> T) -> T {
        self.cx.read(|cx| read(self.palette.read(cx)))
    }

    /// Real threads do the work, so wait for them.
    /// Listing the apps of Windows can take many seconds on a busy PC.
    fn wait(&mut self, right: impl Fn(&Palette) -> bool) {
        for _ in 0..6000 {
            self.cx.run_until_parked();
            if self.read(&right) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never happened");
    }

    fn type_and_wait(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.wait(|this| this.files_state == Some(State::Complete));
    }

    fn wait_for_command(&mut self) -> Command {
        let asked = self.asked.clone();
        self.wait(|_| !asked.borrow().is_empty());
        self.asked.borrow_mut().remove(0)
    }

    fn files(&self) -> Vec<String> {
        self.read(|this| this.files.iter().map(|found| found.item.name.clone()).collect())
    }
}

#[gpui::test]
fn it_opens_with_the_keyboard_and_escape_gives_it_back(cx: &mut TestAppContext) {
    let mut test = open("focus", cx);
    assert!(test.read(Palette::is_open));
    assert!(!test.cx.update(|window, _| test.focus.is_focused(window)));
    assert!(test.read(|this| this.opening.is_none()), "the time to open was logged after painting");

    // Tab stays inside the box, and Escape also works from its buttons.
    for _ in 0..30 {
        test.cx.simulate_keystrokes("tab");
        assert!(test.cx.update(|window, cx| test.palette.read(cx).trap.contains_focused(window, cx)));
    }
    test.cx.simulate_keystrokes("escape");
    assert!(!test.read(Palette::is_open));
    assert!(test.cx.update(|window, _| test.focus.is_focused(window)));

    test.show();
    test.cx.simulate_keystrokes("escape");
    assert!(!test.read(Palette::is_open));
    assert!(test.cx.update(|window, _| test.focus.is_focused(window)));
}

#[gpui::test]
fn enter_opens_and_ctrl_enter_shows_the_file_in_its_folder(cx: &mut TestAppContext) {
    let mut test = open("enter", cx);
    let file = test.folder.disk().join("zqreport.txt");
    // Enter right after typing waits for the files.
    test.cx.simulate_input("zqreport");
    test.cx.simulate_keystrokes("enter");
    assert!(matches!(test.wait_for_command(), Command::Open(files) if files == [file.clone()]));
    assert!(!test.read(Palette::is_open));

    test.show();
    assert!(test.files().is_empty() && test.read(|this| this.text.is_empty()));
    test.type_and_wait("zqreport");
    assert_eq!(test.files(), ["zqreport.txt", "zqreport 2.txt", "old zqreport.txt"]);
    test.cx.simulate_keystrokes("ctrl-enter");
    assert!(matches!(test.wait_for_command(), Command::Reveal(shown) if shown == file));
}

#[gpui::test]
fn a_click_opens_and_a_click_outside_closes(cx: &mut TestAppContext) {
    let mut test = open("mouse", cx);
    test.type_and_wait("zqzebra");
    // A click on the title "Files" leaves the keyboard where it is.
    test.cx.simulate_click(point(px(700.), px(212.)), Modifiers::default());
    test.cx.simulate_input("r");
    assert_eq!(test.read(|this| this.text.clone()), "zqzebrar");
    test.cx.simulate_keystrokes("backspace");
    test.wait(|this| this.files_state == Some(State::Complete) && !this.files.is_empty());
    // The first result under it.
    test.cx.simulate_click(point(px(700.), px(250.)), Modifiers::default());
    let file = test.folder.disk().join("zqzebra.png");
    assert!(matches!(test.wait_for_command(), Command::Open(files) if files == [file]));

    test.show();
    test.cx.simulate_click(point(px(20.), px(500.)), Modifiers::default());
    assert!(!test.read(Palette::is_open));
}

#[gpui::test]
fn a_click_selects_a_file_and_the_next_one_opens_it(cx: &mut TestAppContext) {
    let mut test = open("select", cx);
    test.type_and_wait("zqreport");
    let selected = |test: &Test| test.read(|this| this.selected_path().unwrap().file_name().unwrap().to_owned());
    let (files, second, third) = (test.files(), point(px(700.), px(300.)), point(px(700.), px(345.)));
    assert_eq!(*selected(&test), *files[0]);
    test.cx.simulate_mouse_down(third, MouseButton::Right, Modifiers::default());
    assert_eq!(*selected(&test), *files[2]);
    test.cx.simulate_click(second, Modifiers::default());
    assert_eq!(*selected(&test), *files[1]);
    assert!(test.read(Palette::is_open) && test.asked.borrow().is_empty());
    test.cx.simulate_click(second, Modifiers::default());
    assert!(matches!(test.wait_for_command(), Command::Open(opened) if opened[0].ends_with(&files[1])));
}

#[gpui::test]
fn the_keyboard_stays_in_the_text_when_the_mouse_opens_a_list(cx: &mut TestAppContext) {
    let mut test = open("keyboard", cx);
    test.type_and_wait("zq");
    for button in ["search-where", "search-filter"] {
        let at = test.cx.debug_bounds(button).unwrap().center();
        test.cx.simulate_click(at, Modifiers::default());
        test.cx.simulate_keystrokes("r");
        assert!(test.read(|this| this.text.ends_with('r')), "{button}");
        test.cx.simulate_keystrokes("backspace");
    }
}

#[gpui::test]
fn a_click_never_opens_what_moved_under_the_mouse(cx: &mut TestAppContext) {
    let mut test = open("moved", cx);
    test.type_and_wait("zqreport");
    let first = point(px(700.), px(250.));
    test.cx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    test.cx.update(|_, cx| {
        test.palette.update(cx, |this, cx| {
            this.files.swap(0, 2);
            this.list(cx);
        });
    });
    test.cx.simulate_mouse_up(first, MouseButton::Left, Modifiers::default());
    test.cx.run_until_parked();
    assert!(test.read(|this| this.open_job.is_none()) && test.asked.borrow().is_empty());
}

#[gpui::test]
fn enter_waits_for_the_best_file_and_not_the_first_one(cx: &mut TestAppContext) {
    let mut test = open("best", cx);
    test.type_and_wait("zqreport");
    let (good, weak) = test.read(|this| (this.files[0].clone(), this.files[2].clone()));
    let path = good.path.clone();
    test.cx.update(|window, cx| {
        test.palette.update(cx, |this, cx| {
            this.search(window, cx);
            let job = Running::start("test", move |events, _| {
                events.send(Ok(Answer {
                    found: vec![weak.clone()],
                    total: 1,
                    state: State::ReadingFolders,
                    inside: None,
                }));
                std::thread::sleep(Duration::from_millis(50));
                events.send(Ok(Answer { found: vec![good, weak], total: 2, state: State::Complete, inside: None }));
            });
            this.follow(job.unwrap(), window, cx);
            this.enter(false, window, cx);
        });
    });
    assert!(matches!(test.wait_for_command(), Command::Open(files) if files == [path]));
}

#[gpui::test]
fn long_names_and_tiny_windows_are_drawn(cx: &mut TestAppContext) {
    let mut test = open("tiny", cx);
    test.type_and_wait("zqreport");
    test.cx.update(|_, cx| {
        test.palette.update(cx, |this, cx| {
            for (at, letter) in ["é", "報", "a "].into_iter().enumerate() {
                this.files[at].item.name = letter.repeat(120) + "zqreport";
            }
            this.list(cx);
        });
    });
    for (width, height) in [(1440., 900.), (640., 400.), (320., 240.)] {
        test.cx.simulate_resize(size(px(width), px(height)));
        test.cx.simulate_keystrokes("down");
        test.cx.run_until_parked();
        let list = test.read(|this| this.scroll.bounds().size.height);
        assert!(height < 400. || list >= row::ROW * 2., "too few results fit");
    }
    assert!(test.read(|this| this.moved && this.is_open()));
}

#[gpui::test]
fn only_the_newest_words_count(cx: &mut TestAppContext) {
    let mut test = open("newest", cx);
    test.type_and_wait("zqreport");
    test.cx.simulate_keystrokes("ctrl-a");
    test.cx.simulate_input("zqzebra");
    assert!(!test.files().iter().any(|name| name.contains("report")), "old results go at once");
    test.wait(|this| this.files_state == Some(State::Complete));
    std::thread::sleep(Duration::from_millis(100));
    test.cx.run_until_parked();
    assert_eq!(test.files(), ["zqzebra.png"]);
}

#[gpui::test]
fn the_place_to_look_can_be_chosen(cx: &mut TestAppContext) {
    let mut test = open("scope", cx);
    test.type_and_wait("zqreport");
    assert_eq!(test.files().len(), 3);
    let choose = |test: &mut Test, place| {
        test.cx.update(|window, cx| {
            test.palette.update(cx, |this, cx| {
                this.look_in = Some(place);
                this.search(window, cx);
            });
        });
        test.wait(|this| this.files_state == Some(State::Complete));
    };
    choose(&mut test, LookIn::Folder);
    assert_eq!(test.files(), ["zqreport.txt", "old zqreport.txt"]);
    let scope = |test: &mut Test, place| {
        test.cx.update(|_, cx| {
            test.palette.update(cx, |this, cx| {
                this.look_in = Some(place);
                this.scope(cx)
            })
        })
    };
    let drive = test.folder.disk().ancestors().last().unwrap().to_path_buf();
    assert_eq!(scope(&mut test, LookIn::Drive), Scope::Below(drive));
    assert_eq!(scope(&mut test, LookIn::Everywhere), Scope::Everywhere);
}

#[gpui::test]
fn a_file_that_is_gone_leaves_the_results(cx: &mut TestAppContext) {
    let mut test = open("gone", cx);
    test.type_and_wait("zqreport");
    fs::remove_file(test.folder.disk().join("zqreport.txt")).unwrap();
    test.cx.simulate_keystrokes("enter");
    test.wait(|this| this.message == Some("search.gone"));
    assert_eq!(test.files(), ["zqreport 2.txt", "old zqreport.txt"]);
    assert!(test.read(Palette::is_open) && test.asked.borrow().is_empty());

    fs::remove_dir_all(test.folder.disk()).unwrap();
    test.cx.simulate_input(" 2");
    test.wait(|this| this.message == Some("search.error.missing"));
}

#[gpui::test]
fn commands_run_or_say_why_not(cx: &mut TestAppContext) {
    let mut test = open("commands", cx);
    // Nothing is selected in the folder, so this one cannot run.
    test.type_and_wait(t(ActionId::Rename.action().name));
    test.cx.simulate_keystrokes("enter");
    test.cx.run_until_parked();
    assert_eq!(test.read(|this| this.message), Some("search.blocked.nothing_selected"));
    assert!(test.read(Palette::is_open) && test.asked.borrow().is_empty());

    test.cx.simulate_keystrokes("ctrl-a");
    test.type_and_wait(t(ActionId::NewTab.action().name));
    test.cx.simulate_keystrokes("enter");
    assert!(matches!(test.wait_for_command(), Command::Action(ActionId::NewTab)));
    assert!(test.cx.update(|window, _| test.focus.is_focused(window)), "the command runs where the user was");
}

#[gpui::test]
fn settings_pages_open(cx: &mut TestAppContext) {
    let mut test = open("pages", cx);
    test.type_and_wait("bluetooth and dev");
    test.cx.simulate_keystrokes("enter");
    assert!(matches!(test.wait_for_command(), Command::OpenSettingsPage("ms-settings:bluetooth")));
}

/// Uses the real list of apps, so a failure must not print a name.
#[gpui::test]
fn apps_are_listed_with_icons_and_start_by_their_id(cx: &mut TestAppContext) {
    let mut test = open("apps", cx);
    test.wait(|this| !this.apps.is_empty());
    test.cx.update(|window, cx| {
        test.palette.update(cx, |this, cx| {
            this.show_only(Some(Kind::Apps), window, cx);
        });
    });
    test.wait(|this| this.icons.values().any(Option::is_some));
    let asked = test.read(|this| this.icons.len());
    assert!(asked < 30, "only apps on screen are asked for, not {asked}");
    let first = test.read(|this| this.apps[0].launch_id.clone());
    test.cx.simulate_keystrokes("enter");
    assert!(matches!(test.wait_for_command(), Command::StartApp(id) if id == first));
}

#[gpui::test]
fn arrows_go_around_and_the_choice_stays_when_results_change(cx: &mut TestAppContext) {
    let mut test = open("arrows", cx);
    test.type_and_wait("zqreport");
    let name = |test: &Test| test.read(|this| this.selected().unwrap().name().to_owned());
    assert_eq!(name(&test), "zqreport.txt");
    test.cx.simulate_keystrokes("up");
    assert_eq!(name(&test), "old zqreport.txt", "from the first to the last");
    test.cx.simulate_keystrokes("down");
    assert_eq!(name(&test), "zqreport.txt");
    test.cx.simulate_keystrokes("pagedown up");
    assert_eq!(name(&test), "zqreport 2.txt");
    test.cx.update(|_, cx| {
        test.palette.update(cx, |this, cx| {
            this.files.remove(0);
            this.list(cx);
        });
    });
    assert_eq!(name(&test), "zqreport 2.txt");
}

#[gpui::test]
fn space_belongs_to_the_text_until_the_arrows_were_used(cx: &mut TestAppContext) {
    let mut test = open("space", cx);
    let file = test.folder.disk().join("zqreport.txt");
    test.type_and_wait("zqreport");
    test.cx.simulate_input(" ");
    assert_eq!(test.read(|this| this.text.clone()), "zqreport ");
    test.wait(|this| this.files_state == Some(State::Complete));
    test.cx.simulate_keystrokes("down up space");
    assert!(matches!(test.wait_for_command(), Command::Preview(shown) if shown == file));

    test.show();
    test.type_and_wait("zqreport");
    test.cx.simulate_keystrokes("ctrl-shift-c");
    assert!(matches!(test.wait_for_command(), Command::CopyPath(shown) if shown == file));
}

#[gpui::test]
fn words_that_led_to_something_are_offered_again(cx: &mut TestAppContext) {
    let mut test = open("recent", cx);
    for words in ["zqzebra", "zqreport"] {
        test.type_and_wait(words);
        test.cx.simulate_keystrokes("enter");
        test.wait_for_command();
        test.show();
    }
    let first = |test: &Test| {
        test.read(|this| this.rows.iter().filter_map(Row::choice).take(2).map(Choice::key).collect::<Vec<_>>())
    };
    assert_eq!(first(&test), ["words zqreport", "words zqzebra"]);
    // Enter starts nothing before the user moves.
    assert!(test.read(|this| this.selected().is_none()));
    test.cx.simulate_keystrokes("down down enter");
    test.wait(|this| this.files_state == Some(State::Complete));
    assert_eq!(test.files(), ["zqzebra.png"]);
    assert_eq!(test.cx.read(|cx| test.palette.read(cx).input.read(cx).value()), "zqzebra");
    // Closing without a result keeps nothing new.
    test.cx.simulate_input("x");
    test.cx.simulate_keystrokes("escape");
    test.show();
    assert_eq!(first(&test)[0], "words zqreport");
}

#[gpui::test]
fn the_selected_file_is_looked_into_and_let_go(cx: &mut TestAppContext) {
    let mut test = open("inside", cx);
    test.type_and_wait("zqreport");
    let inside = |test: &Test| test.read(|this| this.inside.as_ref().map(|(path, ..)| path.clone()));
    assert_eq!(inside(&test), Some(test.folder.disk().join("zqreport.txt")));
    assert!(test.read(|this| this.cover.is_none()), "not before the user stays there");
    test.cx.executor().advance_clock(Duration::from_millis(60));
    test.wait(|this| this.cover.is_some());
    test.cx.simulate_keystrokes("down");
    assert!(test.read(|this| this.cover.is_none()));
    test.cx.simulate_keystrokes("escape");
    assert!(test.read(|this| this.cover_job.is_none() && this.inside.is_none()));
}

#[gpui::test]
fn placeholders_come_when_it_takes_a_while_and_stop_ends_it(cx: &mut TestAppContext) {
    let mut test = open("slow", cx);
    test.type_and_wait("zqnothing");
    assert!(test.cx.debug_bounds("search-nothing").is_some());
    test.cx.update(|window, cx| {
        test.palette.update(cx, |this, cx| {
            this.search(window, cx);
            let job = Running::start("test", move |events, cancel| {
                events.send(Ok(Answer { found: Vec::new(), total: 0, state: State::ReadingFolders, inside: None }));
                while !cancel.is_stopped() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
            this.follow(job.unwrap(), window, cx);
        });
    });
    test.wait(|this| this.files_state == Some(State::ReadingFolders));
    assert!(test.cx.debug_bounds("search-waiting").is_none() && test.cx.debug_bounds("search-nothing").is_none());
    test.cx.executor().advance_clock(Duration::from_millis(100));
    test.cx.run_until_parked();
    assert!(test.cx.debug_bounds("search-waiting").is_some());
    test.cx.update(|_, cx| test.palette.update(cx, |this, cx| this.stop(cx)));
    test.cx.run_until_parked();
    assert!(test.cx.debug_bounds("search-waiting").is_none() && test.cx.debug_bounds("search-nothing").is_some());
    assert!(test.read(|this| this.search_job.is_none()));
}

#[gpui::test]
fn the_settings_decide_where_to_look_and_what_to_list(cx: &mut TestAppContext) {
    let mut test = open("wishes", cx);
    // No index runs here, so a whole drive is never read for a letter.
    let look_in = |test: &mut Test| test.cx.update(|_, cx| test.palette.update(cx, |this, cx| this.look_in(cx)));
    assert_eq!(look_in(&mut test), LookIn::Below);
    test.type_and_wait("bluetooth and dev");
    assert!(!test.read(|this| this.rows.is_empty()));
    test.cx.update(|_, cx| Backend::engine(cx).settings.change(|now| now.search_pages = false)).unwrap();
    test.cx.simulate_input("i");
    test.wait(|this| this.files_state == Some(State::Complete));
    assert!(test.read(|this| this.rows.is_empty()));
}

#[gpui::test]
fn chips_and_typed_words_are_the_same_search(cx: &mut TestAppContext) {
    let mut test = open("chips", cx);
    let text = |test: &Test| test.read(|this| this.text.to_string());
    let shown = |test: &mut Test| test.cx.read(|cx| test.palette.read(cx).input.read(cx).value().to_string());
    let press = |test: &mut Test, kind| {
        test.cx.update(|window, cx| test.palette.update(cx, |this, cx| this.show_only(kind, window, cx)));
        test.wait(|this| this.files_state == Some(State::Complete) || this.search_job.is_none());
    };
    test.type_and_wait("zq");
    press(&mut test, Some(Kind::Files));
    assert_eq!((text(&test), shown(&mut test)), ("type:file zq".into(), "type:file zq".into()));
    assert_eq!(test.files().len(), 4);
    // Typing goes on at the end.
    test.type_and_wait("zebra");
    assert_eq!(test.files(), ["zqzebra.png"]);
    press(&mut test, None);
    assert_eq!(text(&test), "zqzebra");

    // The same, typed.
    test.cx.simulate_keystrokes("ctrl-a");
    test.type_and_wait("type:photo zq");
    assert_eq!(test.files(), ["zqzebra.png"]);
    assert!(test.read(|this| this.rows.iter().all(|row| !matches!(row, Row::Title(Kind::Commands | Kind::Pages, _)))));
    press(&mut test, Some(Kind::Folders));
    assert_eq!((text(&test).as_str(), test.files().len()), ("type:folder zq", 0));
}

#[gpui::test]
fn the_chip_for_inside_and_the_menu_change_the_text(cx: &mut TestAppContext) {
    let mut test = open("inside-chip", cx);
    let text = |test: &Test| test.read(|this| this.text.to_string());
    test.type_and_wait("zq");
    let click = |test: &mut Test, name: &'static str| {
        let area = test.cx.debug_bounds(name).unwrap();
        test.cx.simulate_click(area.center(), Modifiers::default());
        test.cx.run_until_parked();
    };
    click(&mut test, "search-inside");
    assert_eq!(text(&test), "text:zq");
    // This test has no program for it, and names still work.
    test.wait(|this| this.message == Some("search.error.inside"));
    click(&mut test, "search-inside");
    test.wait(|this| this.files_state == Some(State::Complete));
    assert_eq!((text(&test).as_str(), test.files().len()), ("zq", 4));

    let menu = test.cx.update(|_, cx| chips::filter_menu(&test.palette, cx));
    let labels: Vec<_> = menu.all().map(|row| row.label).collect();
    let all = ["search.filter.type", "search.filter.changed", "search.filter.size", "search.filter.details"];
    assert_eq!(labels, all);
    let photos = menu.row(0).unwrap().sub.as_ref().unwrap().row(1).unwrap().clone();
    let crate::menus::Choice::Do(work) = photos.choice else { panic!() };
    test.cx.update(|window, cx| work(window, cx));
    assert_eq!((text(&test).as_str(), photos.checked), ("type:photo zq", Some(false)));
    let menu = test.cx.update(|_, cx| chips::filter_menu(&test.palette, cx));
    assert_eq!(menu.row(0).unwrap().sub.as_ref().unwrap().row(1).unwrap().checked, Some(true));
    for row in menu.all().chain(menu.all().filter_map(|row| row.sub.as_ref()).flat_map(|menu| menu.all())) {
        assert_ne!(t(row.label), row.label);
    }
}

#[gpui::test]
fn a_file_with_the_words_inside_shows_its_line(cx: &mut TestAppContext) {
    let mut test = open("line", cx);
    test.type_and_wait("zqreport");
    let found = test.read(|this| this.files.clone());
    let line = MatchLine { number: Some(7), text: "the größe zq 報".repeat(30), marks: vec![(4, 11)] };
    let looked = backend_core::search::Looked { read: 9, skipped: 2 };
    let inside = InsideFiles { lines: [(found[0].path.clone(), line)].into(), looked, is_cut: false };
    test.cx.simulate_keystrokes("ctrl-a");
    test.cx.simulate_input("text:zq");
    test.cx.update(|window, cx| {
        test.palette.update(cx, |this, cx| {
            this.search(window, cx);
            let job = Running::start("test", move |events, _| {
                let answer = Answer { found, total: 3, state: State::ReadingFiles, inside: Some(inside) };
                events.send(Ok(answer.clone()));
                events.send(Ok(Answer { state: State::Complete, ..answer }));
            });
            this.follow(job.unwrap(), window, cx);
        });
    });
    test.wait(|this| this.files_state == Some(State::Complete));
    let heights = test.read(|this| this.heights.iter().map(|size| size.height).collect::<Vec<_>>());
    assert_eq!(heights, [row::TITLE, row::height(true), row::height(false), row::height(false)]);
    assert_eq!(test.read(Palette::passed_over).unwrap(), t_with("search.passed_over.many", 2));
    for (width, height) in [(1440., 900.), (320., 240.)] {
        test.cx.simulate_resize(size(px(width), px(height)));
        test.cx.run_until_parked();
    }
    assert_eq!(test.cx.update(|_, cx| test.palette.update(cx, |this, cx| this.look_in(cx))), LookIn::Below);
}

#[gpui::test]
fn nothing_inside_yet_is_told_and_asks_for_no_program(cx: &mut TestAppContext) {
    let mut test = open("empty-inside", cx);
    test.type_and_wait("text:");
    assert!(test.read(|this| this.message.is_none() && this.files.is_empty()));
    assert!(test.cx.debug_bounds("search-nothing").is_some());
}

#[gpui::test]
fn an_icon_can_be_drawn(cx: &mut TestAppContext) {
    let icon = IconPixels { width: 2, height: 1, rgba: vec![10, 20, 30, 40, 50, 60, 70, 80] };
    let drawn = cx.update(|cx| crate::ui::icons::app(icon).to_image_data(cx.svg_renderer())).unwrap();
    // GPUI keeps blue first.
    assert_eq!(drawn.as_bytes(0).unwrap(), [30, 20, 10, 40, 70, 60, 50, 80]);
}

/// Prints how long opening and one more letter take. Run it alone in a release build:
/// `cargo test --release -p frontend palette_speed -- --ignored --nocapture`
#[gpui::test]
#[ignore = "a measurement"]
fn palette_speed(cx: &mut TestAppContext) {
    let mut test = open("speed", cx);
    let started = std::time::Instant::now();
    test.cx.simulate_keystrokes("escape");
    test.show();
    println!("open: {:?}", started.elapsed());
    test.type_and_wait("zq");
    let found = test.read(|this| this.files[0].clone());
    let files = (0..200).map(|at| Found { path: format!(r"C:\folder\zq {at}").into(), ..found.clone() }).collect();
    test.cx.update(|_, cx| {
        test.palette.update(cx, |this, cx| {
            this.files = files;
            this.list(cx);
        });
    });
    let started = std::time::Instant::now();
    for _ in 0..100 {
        test.cx.simulate_keystrokes("down");
    }
    println!("one key with 200 files: {:?}", started.elapsed() / 100);
}

#[gpui::test]
fn a_mistake_is_explained_and_a_typing_mistake_still_finds_the_file(cx: &mut TestAppContext) {
    let mut test = open("mistake", cx);
    let mistake = |test: &Test| test.read(|this| this.mistake.clone());
    test.type_and_wait("zqreport size:big");
    assert_eq!(mistake(&test), Some(t("search.mistake.size").into()));
    assert_eq!(test.files().len(), 3, "the rest still counts");
    for (typed, right) in [
        ("tag:nothing", t_with("search.mistake.tag", "nothing")),
        ("regex:(a", t("search.mistake.pattern").into()),
        ("date:may", t("search.mistake.date").into()),
        ("siz:>1mb", t_with("search.mistake.filter", "siz")),
    ] {
        test.cx.simulate_keystrokes("ctrl-a");
        test.type_and_wait(typed);
        assert_eq!(mistake(&test), Some(right.into()), "{typed}");
        assert!(test.files().is_empty() && test.cx.debug_bounds("search-nothing").is_some(), "{typed}");
    }
    test.cx.simulate_keystrokes("ctrl-a");
    test.type_and_wait("zqreprot *.txt");
    assert_eq!(mistake(&test), None);
    assert_eq!(test.files().len(), 3);
}

#[gpui::test]
fn the_results_open_as_a_folder(cx: &mut TestAppContext) {
    let mut test = open("folder", cx);
    assert!(test.cx.debug_bounds("search-open").is_none(), "nothing was typed");
    test.type_and_wait("zqreport");
    let button = test.cx.debug_bounds("search-open").unwrap().center();
    test.cx.simulate_click(button, Modifiers::default());
    let found = LookFor { words: "zqreport".into(), folder: Some(test.folder.disk()) };
    let is_it = |command| matches!(command, Command::Go(Place::List(Listed::Found(search))) if search == found);
    assert!(is_it(test.wait_for_command()));
    test.show();
    test.type_and_wait("zqreport");
    test.cx.simulate_keystrokes("alt-enter");
    assert!(is_it(test.wait_for_command()));
}
