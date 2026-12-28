//! The page in a window without a screen, with real settings in a folder of its own.
//!
//! Nothing here starts with Windows, takes the place of File Explorer or empties an index.

#[path = "settings/extensions.rs"]
mod add_ons;
#[path = "settings/network.rs"]
mod network;
#[path = "settings/pages.rs"]
mod pages;

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use backend_core::{
    actions::{ACTIONS, KeyMap},
    items::{Item, ItemKind},
    settings::{Accent, Language, NewTab, Theme},
};
use backend_engine::{
    Engine,
    ease::Ease,
    search::{Explored, IndexDrive, IndexInfo, IndexState, KindShare, TextIndexInfo, TextIndexState},
};
use gpui::{
    Bounds, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, ParentElement, Pixels, Render,
    Styled, TestAppContext, VisualTestContext, div, point, px, size,
};
use gpui_component::Root;

use super::*;
use crate::{app::Command, menus};

/// The sheet in a window of 1280 by 800, and in the smallest window.
const SHEETS: [(f32, f32); 2] = [(1020., 730.), (372., 330.)];

struct Folder(crate::free_folder::FreeFolder);

impl Folder {
    fn new() -> Self {
        Self(crate::free_folder::free_folder("settings-page"))
    }
}

struct Host(Entity<SettingsView>);

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone()).child(menus::layer(window, cx))
    }
}

struct Test<'a> {
    view: Entity<SettingsView>,
    /// What the page asked the window for.
    asked: Rc<RefCell<Vec<Command>>>,
    cx: &'a mut VisualTestContext,
    folder: Folder,
}

impl<'a> Test<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        let folder = Folder::new();
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            Backend::install(Engine::new(&folder.0), cx);
            theme::apply(&Settings::default(), cx);
        });
        let asked = Rc::new(RefCell::new(Vec::new()));
        let heard = asked.clone();
        let run: Run = Rc::new(move |command, _, _| heard.borrow_mut().push(command));
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| SettingsView::new(run, window, cx));
            view = Some(page.clone());
            let host = cx.new(|_| Host(page));
            Root::new(host, window, cx)
        });
        let mut test = Self { view: view.unwrap(), asked, cx, folder };
        test.resize(SHEETS[0]);
        test
    }

    fn resize(&mut self, (width, height): (f32, f32)) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.draw();
    }

    /// Twice, because the first time shows how much room there is.
    fn draw(&mut self) {
        for _ in 0..2 {
            self.cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            self.cx.run_until_parked();
        }
    }

    fn sees(&mut self, name: &str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(Box::leak(name.to_string().into_boxed_str()))
    }

    fn click(&mut self, name: &str) {
        let at = self.sees(name).unwrap_or_else(|| panic!("{name} is not there")).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.draw();
    }

    fn press(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        let down = KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false };
        self.cx.simulate_event(down);
        self.cx.simulate_event(KeyUpEvent { keystroke });
        self.draw();
    }

    fn open(&mut self, title: &str) {
        let page = PAGES.iter().position(|page| page.title == title).unwrap();
        self.view.update_in(self.cx, |view, window, cx| view.go(page, window, cx));
        self.draw();
    }

    fn saved(&self) -> Settings {
        let text = fs::read(self.folder.0.join("settings.json")).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// Waits for the thread that saves.
    fn until(&mut self, what: &str, is_so: impl Fn(&Settings) -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !is_so(&self.saved()) || !self.view.read_with(self.cx, |view, _| is_so(&view.saved)) {
            assert!(Instant::now() < limit, "{what}");
            std::thread::sleep(Duration::from_millis(5));
            self.cx.run_until_parked();
        }
        self.draw();
    }
}

#[gpui::test]
fn a_click_shows_at_once_and_is_saved(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.click("settings.theme-settings.dark");
    // Before any thread had time to save.
    assert!(test.view.read_with(test.cx, |view, _| view.now.theme == Theme::Dark));
    assert!(test.cx.update(|_, cx| theme::colors(cx).dark));
    test.until("the theme is saved", |saved| saved.theme == Theme::Dark);
    test.click("settings.accent.red");
    test.until("the accent is saved", |saved| saved.accent == Accent::Red && saved.theme == Theme::Dark);

    test.click("settings.files");
    test.click("switch-Hidden files");
    test.until("the switch is saved", |saved| saved.show_hidden);
}

#[gpui::test]
fn a_switch_stays_beside_its_name_at_every_width(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    for page in ["settings.home", "settings.windows"] {
        test.open(page);
        for width in (372..1500).step_by(60) {
            test.resize((width as f32, 730.));
            let page = test.sees("settings-content").unwrap();
            let rows: Vec<_> = PAGES[test.view.read_with(test.cx, |view, _| view.page)]
                .columns
                .iter()
                .flat_map(|groups| groups.iter().flat_map(|group| group.rows))
                .filter(|row| matches!(row.control, options::Control::Switch(..)))
                .collect();
            assert!(!rows.is_empty());
            for row in rows {
                let switch = test.sees(&format!("switch-{}", t(row.label))).unwrap();
                let name = test.sees(&format!("name-{}", t(row.label))).unwrap();
                assert!(name.right() <= switch.left() && switch.right() <= page.right(), "{} at {width}", row.label);
                assert!(name.top() < switch.bottom() && switch.top() < name.bottom(), "{} at {width}", row.label);
            }
        }
    }
}

#[gpui::test]
fn a_list_opens_a_menu_with_the_values(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.home");
    test.click("settings.new_tab");
    // The menu ends where the button ends, so it does not hang over the edge of the page.
    let (button, row) = (test.sees("settings.new_tab").unwrap(), test.sees("settings.same_folder").unwrap());
    assert!(row.right() <= button.right(), "{row:?} {button:?}");
    assert!(test.sees("settings.same_folder").is_some());
    test.cx.simulate_keystrokes("down down enter");
    test.until("the choice is saved", |saved| saved.new_tab == NewTab::SameFolder);
}

#[gpui::test]
fn the_keyboard_reaches_and_changes_controls(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.files");
    test.click("switch-Hidden files");
    test.until("on", |saved| saved.show_hidden);
    test.press("space");
    test.until("off again", |saved| !saved.show_hidden);
    // The next stop is the next switch.
    test.cx.simulate_keystrokes("tab");
    test.press("enter");
    test.until("endings", |saved| saved.show_endings != Settings::default().show_endings);
}

fn own_keys(saved: &Settings, action: &str) -> Vec<String> {
    saved.keys.get(action).cloned().unwrap_or_default()
}

#[gpui::test]
fn new_keys_are_pressed_and_taken_from_another_action_after_a_warning(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    // High enough to click everything without scrolling.
    test.resize((1020., 4000.));
    test.open("settings.shortcuts");
    test.click("keys-rename");
    test.press("ctrl-m");
    assert!(test.sees("keys-taken").is_none());
    test.press("enter");
    test.until("free keys are saved", |saved| own_keys(saved, "rename") == ["ctrl+m"]);

    // Two presses. The first one belongs to the search.
    test.click("keys-new_file");
    test.press("ctrl-k");
    assert!(test.sees("keys-taken").is_some());
    test.press("tab");
    assert!(test.sees("settings.keys.take").is_some());
    test.click("settings.keys.take");
    test.until("both changed", |saved| {
        own_keys(saved, "new_file") == ["ctrl+k tab"] && own_keys(saved, "show_commands") == ["ctrl+e", "f3"]
    });
    // Every text says so at once.
    let shown = test.cx.update(|_, cx| crate::ui::keys::text_of(backend_core::actions::ActionId::ShowCommands, cx));
    assert_eq!(shown.as_deref(), Some("Ctrl E"));

    test.click("keys-rename");
    test.press("ctrl-q");
    test.press("escape");
    assert!(test.sees("new-keys").is_none());
    assert_eq!(own_keys(&test.saved(), "rename"), ["ctrl+m"], "Escape changes nothing");
    test.click("keys-rename");
    test.click("settings.keys.remove");
    test.until("no keys", |saved| saved.keys.get("rename").is_some_and(Vec::is_empty));
    test.click("keys-rename");
    test.click("settings.keys.usual");
    test.until("the usual ones", |saved| !saved.keys.contains_key("rename"));
}

#[gpui::test]
fn the_toolbar_and_home_are_put_in_order(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.resize((1020., 4000.));
    test.open("settings.files");
    let press = |test: &mut Test, name: &'static str| {
        let button = test.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap_or_default();
        assert!(button.contains(name), "{name}");
    };
    test.cx.simulate_accessibility_activation();
    test.draw();
    press(&mut test, "Remove Cut");
    press(&mut test, "Move Copy up");
    test.cx.update(|_, cx| app::change_settings(|new| new.toolbar = vec!["copy".into(), "of_the_future".into()], cx));
    test.until("two buttons", |saved| saved.toolbar.len() == 2);
    assert!(test.sees("tool-copy").is_some() && test.sees("tool-cut").is_none());
    test.click("settings.toolbar.usual");
    test.until("the usual ones", |saved| saved.toolbar == Settings::default().toolbar);
    test.click("settings.toolbar.add");
    // The long menu may open with a row under the pointer.
    test.cx.simulate_keystrokes("home enter");
    test.until("one more gap", |saved| saved.toolbar.last().is_some_and(|name| name == "gap"));

    test.open("settings.home");
    test.click("switch-Recent files");
    test.until("off", |saved| !saved.home_recent);
    test.click("switch-Show Home");
    test.until("no Home", |saved| !saved.show_home);
}

#[gpui::test]
fn a_dragged_slider_changes_the_screen_and_is_saved_once_at_the_end(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.0.join("settings.json");
    let bar = test.sees("slider-settings.row_height").unwrap();
    let at = |part: f32| point(bar.left() + bar.size.width * part, bar.center().y);
    let none = Modifiers::default();
    test.cx.simulate_mouse_down(at(0.4), MouseButton::Left, none);
    for part in [0.5, 0.6, 0.7, 0.98] {
        test.cx.simulate_mouse_move(at(part), MouseButton::Left, none);
        test.draw();
    }
    let now = test.view.read_with(test.cx, |view, _| view.now.row_height);
    assert!(now >= 58, "{now}");
    assert_eq!(test.cx.update(|_, cx| theme::sizes(cx).row), f32::from(now));
    std::thread::sleep(Duration::from_millis(100));
    test.cx.run_until_parked();
    assert!(!file.exists(), "nothing is written while the slider moves");
    test.cx.simulate_mouse_up(at(0.98), MouseButton::Left, none);
    test.until("the height is saved", |saved| saved.row_height == now);

    // With the keyboard each step counts.
    test.click("switch-Animations");
    test.cx.simulate_keystrokes("tab left");
    test.until("one step slower", |saved| saved.motion_speed == 90);
}

#[gpui::test]
fn an_edit_from_elsewhere_moves_the_controls(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.update(|_, cx| app::change_settings(|settings| settings.corners = 4, cx));
    test.until("the page follows", |saved| saved.corners == 4);
    let slider = test.view.read_with(test.cx, |view, _| view.sliders["settings.corners"].0.clone());
    assert_eq!(slider.read_with(test.cx, |slider, _| slider.value().end()), 4.);
}

#[gpui::test]
fn the_search_shows_settings_of_all_pages(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.click("settings-find");
    test.cx.simulate_input("recycle");
    test.draw();
    assert!(test.sees("switch-Use the Recycle Bin").is_some());
    assert!(test.sees("settings.theme-settings.dark").is_none());
    test.click("switch-Use the Recycle Bin");
    test.until("it works from here", |saved| !saved.use_recycle_bin);
    test.click("settings.look");
    assert!(test.sees("settings.theme-settings.dark").is_some());
}

/// Two parts with the same id end a test, once something like a screen reader listens.
#[gpui::test]
fn each_part_of_a_search_has_a_place_of_its_own(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.simulate_accessibility_activation();
    for letter in 'a'..='z' {
        test.click("settings-find");
        test.cx.simulate_keystrokes("ctrl-a");
        test.cx.simulate_input(&letter.to_string());
        test.draw();
    }
}

#[gpui::test]
fn reset_asks_first_and_keeps_what_it_does_not_know(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let change = |settings: &mut Settings| {
        settings.corners = 4;
        settings.shared_folder = "X:\\shared".into();
        settings.other.insert("of_a_newer_version".into(), true.into());
    };
    test.cx.update(|_, cx| app::change_settings(change, cx));
    test.until("changed", |saved| saved.corners == 4);
    test.open("settings.windows");
    test.click("settings.reset");
    test.click("settings.reset.cancel");
    assert_eq!(test.saved().corners, 4);
    test.click("settings.reset");
    test.click("settings.reset");
    test.until("reset", |saved| saved.corners == 20 && saved.other.contains_key("of_a_newer_version"));
    assert_eq!(test.saved().shared_folder, "X:\\shared");
}

#[gpui::test]
fn the_index_page_shows_drives_and_what_is_inside(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.search");
    assert!(test.sees("settings.index.build").is_none(), "nothing to build while it is off");
    let drive =
        |root: &str| IndexDrive { root: root.into(), names: 600_000, reading: false, skipped: false, updated: None };
    let info = IndexInfo {
        state: IndexState::Ready,
        names: 1_204_310,
        memory: 90 << 20,
        disk: 60 << 20,
        drives: vec![drive(r"C:\"), drive(r"E:\")],
    };
    let kinds = vec![KindShare { ending: "pdf".into(), files: 12, bytes: 4096 }];
    test.view.update(test.cx, |view, cx| view.show_index(info.clone(), Explored::Kinds(kinds.clone()), cx));
    test.draw();
    assert!(test.sees("settings.index.build").is_some());
    assert!(test.sees("settings.explore-settings.explore.largest").is_some());
    test.click("switch-Search in E:");
    test.until("the drive is left out", |saved| saved.index_skips == ["E:"]);
    // The real numbers came, and this test has no index.
    test.view.update(test.cx, |view, cx| view.show_index(info, Explored::Kinds(kinds), cx));
    test.draw();
    test.click("switch-Search in E:");
    test.until("and back in", |saved| saved.index_skips.is_empty());
}

#[gpui::test]
fn the_index_of_text_is_off_until_a_switch_and_a_folder(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.search");
    assert!(test.view.read_with(test.cx, |view, _| !view.now.text_index && view.now.text_index_folders.is_empty()));
    let folder = std::env::temp_dir().join("no such folder").display().to_string();
    let (first, again) = (folder.clone(), folder.clone());
    test.view.update(test.cx, |view, cx| {
        view.add_text_folders(vec![first], cx);
        view.add_text_folders(vec![again], cx);
    });
    test.until("each folder is added once", |saved| saved.text_index_folders == [folder.clone()]);
    test.draw();
    test.click("switch-Find text inside files at once");
    test.until("it is on", |saved| saved.text_index);
    test.click("settings.text_index.remove");
    test.until("the folder is gone", |saved| saved.text_index_folders.is_empty());
    let info = TextIndexInfo { state: TextIndexState::Ready, files: 3, disk: 13 << 20 };
    test.view.update(test.cx, |view, cx| {
        view.index.text = Some(info);
        cx.notify();
    });
    test.draw();
    test.click("settings.text_index.delete");
    test.until("one click turns it off too", |saved| !saved.text_index);
}

#[gpui::test]
fn a_file_of_the_index_is_shown_in_its_folder(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.search");
    let info = IndexInfo { state: IndexState::Ready, names: 1, memory: 0, disk: 0, drives: Vec::new() };
    let file = PathBuf::from(r"C:\a\large.iso");
    let item = Item {
        name: "large.iso".into(),
        kind: ItemKind::File,
        size: 7 << 30,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    };
    let found = backend_engine::search::Found { path: file.clone(), item, rank: 0 };
    test.view.update(test.cx, |view, cx| view.show_index(info, Explored::Files(vec![found]), cx));
    test.draw();
    test.click("settings-found-0");
    assert!(matches!(&test.asked.borrow()[..], [Command::Reveal(shown)] if *shown == file));
}

#[gpui::test]
fn nothing_is_read_again_for_a_page_that_is_not_on_the_screen(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.search");
    test.open("settings.look");
    test.cx.executor().advance_clock(Duration::from_secs(5));
    test.cx.run_until_parked();
    assert!(!test.view.read_with(test.cx, |view, _| view.index.is_watching()));
}

#[gpui::test]
fn every_page_fits_in_a_large_and_in_the_smallest_window(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    all_pages_fit(&mut test);
}

#[gpui::test]
fn long_german_words_and_larger_text_fit_too(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.cx.update(|_, cx| {
        let ease = Ease { contrast: None, text: 150, has_animations: true };
        cx.set_global(theme::WindowsEase(ease));
        app::change_settings(|new| new.language = Language::German, cx);
    });
    test.until("the language", |saved| saved.language == Language::German);
    assert_eq!(t("settings.title"), "Einstellungen");
    let hint = |test: &mut Test| {
        test.cx.run_until_parked();
        test.view.read_with(test.cx, |view, cx| view.find.read(cx).presentation().placeholder().clone())
    };
    assert_eq!(hint(&mut test), t("settings.find"));
    all_pages_fit(&mut test);
}

#[gpui::test]
fn letters_of_every_writing_can_be_typed(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.click("settings-find");
    for word in ["写真", "しゃしん", "तस्वीरें", "صور"] {
        test.cx.simulate_keystrokes("ctrl-a");
        test.cx.simulate_input(word);
        assert_eq!(test.view.read_with(test.cx, |view, _| view.wanted.clone()), word);
    }
}

fn all_pages_fit(test: &mut Test) {
    for sheet in SHEETS {
        test.resize(sheet);
        for page in PAGES {
            test.open(page.title);
            let content = test.sees("settings-content").unwrap();
            assert!(content.right() <= px(sheet.0) && content.size.width > px(250.), "{content:?}");
            assert!(test.sees("settings-find").unwrap().right() <= px(sheet.0));
            assert!(test.sees(page.title).unwrap().right() <= content.left());
            for setting in page.columns.into_iter().flatten().flat_map(|group| group.rows) {
                let names = match &setting.control {
                    Control::Switch(..) => vec![format!("switch-{}", t(setting.label))],
                    Control::Choice(picks) => {
                        picks.iter().map(|pick| format!("{}-{}", setting.label, pick.label)).collect()
                    }
                    Control::List(_) => vec![setting.label.to_string()],
                    Control::Slider(_) => vec![format!("slider-{}", setting.label)],
                    _ => Vec::new(),
                };
                for name in names {
                    let area = test.sees(&name).unwrap_or_else(|| panic!("{name} is not drawn"));
                    let fits = area.left() >= content.left() && area.right() <= content.right();
                    assert!(fits && area.size.width >= px(26.), "{name} {area:?} in {content:?}");
                }
            }
        }
    }
}

#[gpui::test]
fn the_shortcuts_fit_and_backspace_is_where_the_user_put_it(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    for (width, height) in [(1280., 800.), (640., 400.)] {
        test.resize((width, height));
        test.cx.update(show_help);
        test.draw();
        let first = test.sees("settings.help.open").unwrap();
        let other = test.sees("settings.help.search").unwrap();
        assert!(first.left() >= px(0.) && first.right() < other.left() && other.right() <= px(width));
        assert!(first.top() > px(0.) && first.bottom() < px(height), "{first:?}");
        test.cx.simulate_keystrokes("escape");
        test.draw();
        assert!(test.sees("settings.help.open").is_none());
    }
}

#[gpui::test]
fn every_action_with_a_shortcut_is_on_the_page(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.resize((1280., 2400.));
    test.cx.update(show_help);
    test.draw();
    let lines = test.cx.update(|_, cx| help::all(cx));
    for action in ACTIONS {
        let found = lines.iter().filter(|(_, id)| *id == action.id).count();
        assert_eq!(found, usize::from(KeyMap::default().of(action.id).next().is_some()), "{}", action.name);
    }
    for (name, _) in lines {
        assert!(test.sees(name).is_some(), "{name}");
    }
}

#[gpui::test]
fn what_is_drawn_on_colours_can_be_seen(cx: &mut TestAppContext) {
    fn light(color: gpui::Rgba) -> f32 {
        let part = |part: f32| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
        0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
    }
    fn contrast(one: gpui::Rgba, other: gpui::Rgba) -> f32 {
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }
    cx.update(|cx| {
        gpui_component::init(cx);
        for theme in [Theme::Light, Theme::Dark] {
            for (accent, name) in controls::ACCENTS {
                assert!(
                    contrast(gpui::rgb(theme::ON_STRONG_ACCENT), theme::accent_color(accent, false)) >= 4.5,
                    "{name}"
                );
                theme::apply(&Settings { theme, accent, ..Settings::default() }, cx);
                let (colors, quiet) = (theme::colors(cx), crate::ui::controls::quiet(cx));
                for (text, behind) in [
                    (colors.text, colors.frame),
                    (colors.text, quiet),
                    (colors.text, colors.selected),
                    (colors.danger, quiet),
                    (colors.success, colors.panel),
                    (colors.muted, quiet),
                ] {
                    let contrast = contrast(text, behind);
                    assert!(contrast >= 4.5, "{theme:?} {name}: {text:?} on {behind:?} has {contrast}");
                }
            }
        }
    });
}

#[gpui::test]
fn the_report_is_seen_before_it_can_be_saved(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let logs = test.folder.0.join("logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("app.log"), "{\"event\":\"app.ready\"}\n".repeat(500)).unwrap();
    test.resize((1020., 4000.));
    test.open("settings.windows");
    assert!(test.sees("settings.diagnostics.save").is_none());
    test.click("settings.diagnostics.look");
    let limit = Instant::now() + Duration::from_secs(20);
    while test.sees("report").is_none() {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
        test.draw();
    }
    let (report, content) = (test.sees("report").unwrap(), test.sees("settings-content").unwrap());
    assert!(report.left() >= content.left() && report.right() <= content.right(), "{report:?}");
    assert!(test.sees("settings.diagnostics.save").is_some());
    test.click("report");
    test.press("end");
    test.press("pageup");
    let top = test.view.read_with(test.cx, |view, _| match &view.diagnosis {
        Diagnosis::Shown { top, report, .. } => Some((*top, report.lines.len())),
        _ => None,
    });
    assert_eq!(top, Some((489, 502)));
    test.click("settings.diagnostics.close");
    assert!(test.sees("report").is_none());
}

#[gpui::test]
fn folders_with_photos_are_added_beside_the_usual_one_and_removed(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    // High enough to click everything without scrolling.
    test.resize((1020., 4000.));
    test.open("settings.files");
    let chosen = |test: &mut Test| {
        test.cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.photo_folders.clone()))
    };
    let (usual, new) = (PathBuf::from(r"C:\Pictures"), PathBuf::from(r"D:\Photos"));
    test.view.update(test.cx, |view, cx| {
        let new = new.clone();
        view.change(
            move |settings| settings.add_photo_folders(std::slice::from_ref(&usual), &[new.clone(), new.clone()]),
            cx,
        );
    });
    test.draw();
    assert_eq!(chosen(&mut test), [r"C:\Pictures", r"D:\Photos"]);
    // Adding one more does not bring back the usual one.
    test.click("settings.photo_folders.remove");
    test.draw();
    let left = chosen(&mut test);
    assert_eq!(left.len(), 1);
    test.view.update(test.cx, |view, cx| {
        view.change(|settings| settings.add_photo_folders(&[r"C:\Pictures".into()], &[r"E:\More".into()]), cx);
    });
    assert_eq!(chosen(&mut test), [left[0].as_str(), r"E:\More"]);
}

#[gpui::test]
fn an_app_that_runs_from_a_folder_offers_nothing_that_changes_windows(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let ready = format!("switch-{}", t("settings.keep_running"));
    let start = format!("switch-{}", t("settings.start_with_windows"));
    test.open("settings.home");
    assert!(test.sees(&ready).is_some() && test.sees(&start).is_some());
    test.cx.cx.update(|cx| app::portable::install(false, cx));
    test.open("settings.home");
    assert!(test.sees(&ready).is_none() && test.sees(&start).is_none());
    assert!(test.sees("settings-content").is_some());
}

#[test]
fn a_portable_copy_offers_nothing_that_writes_to_windows() {
    for label in ["settings.takeover", "settings.start_with_windows", "settings.keep_running", "settings.autoplay"] {
        let setting = options::Setting { label, control: options::Control::Part(options::Part::AutoPlay) };
        assert!(setting.is_offered(false) && !setting.is_offered(true), "{label}");
    }
}
