use std::{fs, path::PathBuf};

use gpui::{TestAppContext, point};
use gpui_component::Root;

use super::*;
use crate::menus::{
    rows::Choice,
    tests::{Test, folder_with},
};

fn install(test: &mut Test, name: &str, actions: serde_json::Value) {
    let text = serde_json::json!({
        "interface": 1, "id": format!("test.{}", name.to_lowercase()), "name": name, "version": "1",
        "program": "a.exe", "wants": ["names"], "actions": actions,
    });
    let manifest = backend_core::settings::Manifest::read(text.to_string().as_bytes()).unwrap();
    test.cx.update(|_, cx| Backend::engine(cx).settings.try_out(|settings| settings.add_extension(manifest)));
}

/// The names of all rows for these files, with a line above each add-on.
fn rows(test: &mut Test, items: &[&str], is_folder: bool) -> Vec<String> {
    let folder = PathBuf::from(r"C:\files");
    let items = items.iter().map(|item| folder.join(item)).collect();
    let target = Target { folder, items, is_drop: false };
    let run: Run = Rc::new(|_, _, _| {});
    let row = test.cx.update(|_, cx| row(&target, is_folder, &run, cx));
    let menu = row.and_then(|row| row.sub).unwrap_or_default();
    menu.all().map(|row| row.name.clone().unwrap().to_string()).collect()
}

#[gpui::test]
fn each_action_is_only_for_its_files_and_below_the_name_of_its_add_on(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    assert!(rows(&mut test, &["a.txt"], false).is_empty());
    let actions = serde_json::json!([{"id": "a", "name": "Count", "endings": ["txt"]}, {"id": "b", "name": "Any"}]);
    install(&mut test, "Lines", actions);
    install(&mut test, "Other", serde_json::json!([{"id": "a", "name": "Look into", "folders": true}]));
    assert_eq!(rows(&mut test, &["a.txt", "B.TXT"], false), ["Lines", "Count", "Any", "Other", "Look into"]);
    assert_eq!(rows(&mut test, &["a.txt", "b.png"], false), ["Lines", "Any", "Other", "Look into"]);
    assert_eq!(rows(&mut test, &["folder"], true), ["Other", "Look into"]);
    assert!(rows(&mut test, &[], false).is_empty());
    test.cx
        .update(|_, cx| Backend::engine(cx).settings.try_out(|settings| settings.use_extension("test.lines", false)));
    assert_eq!(rows(&mut test, &["a.txt"], false), ["Other", "Look into"]);
}

#[gpui::test]
fn the_name_of_an_add_on_cannot_be_chosen(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    install(&mut test, "Lines", serde_json::json!([{"id": "b", "name": "Any"}]));
    let target = Target { folder: "C:/".into(), items: vec!["C:/a.txt".into()], is_drop: false };
    let run: Run = Rc::new(|_, _, _| {});
    let row = test.cx.update(|_, cx| row(&target, false, &run, cx)).unwrap();
    let menu = row.sub.unwrap();
    let name = menu.row(0).unwrap();
    assert!(name.blocked.is_some() && matches!(name.choice, Choice::Nothing));
}

/// The dialogs need a window of the component library.
struct Dialogs<'a> {
    cx: &'a mut gpui::VisualTestContext,
    asked: Rc<std::cell::RefCell<Vec<Command>>>,
    ask: Ask,
}

struct Empty;

impl gpui::Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

impl<'a> Dialogs<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            crate::ui::theme::apply(&Default::default(), cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let empty = cx.new(|_| Empty);
            Root::new(empty, window, cx)
        });
        let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
        let heard = asked.clone();
        let ask = Ask {
            name: "Lines".into(),
            add_on: "test.lines".into(),
            action: "a".into(),
            items: vec!["C:/files/a.txt".into()],
            to: "C:/files".into(),
            run: Rc::new(move |command, _, _| heard.borrow_mut().push(command)),
        };
        Self { cx, asked, ask }
    }

    fn show(&mut self, tell: Option<&str>, files: &[&str]) {
        let files = files.iter().map(PathBuf::from).collect();
        let outcome = Outcome { tell: tell.map(String::from), files };
        self.cx.update(|window, cx| show(&self.ask, outcome, window, cx));
        self.draw();
    }

    fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        self.cx.run_until_parked();
    }

    fn click(&mut self, name: &'static str) {
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
        self.cx.simulate_click(at, gpui::Modifiers::default());
        self.draw();
    }
}

#[gpui::test]
fn new_files_are_copied_only_after_a_yes(cx: &mut TestAppContext) {
    let mut test = Dialogs::new(cx);
    test.show(Some("Two lists"), &["C:/work/a.csv", "C:/work/b.csv"]);
    test.click("add-on-no");
    assert!(test.asked.borrow().is_empty() && test.cx.debug_bounds("add-on-save").is_none());
    test.show(None, &["C:/work/a.csv"]);
    test.click("add-on-save");
    let asked = test.asked.borrow();
    let [Command::Work(FileWork::Copy { items, to })] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!((items.as_slice(), to), (&["C:/work/a.csv".into()][..], &PathBuf::from("C:/files")));
}

#[gpui::test]
fn a_long_message_stays_inside_the_window(cx: &mut TestAppContext) {
    let mut test = Dialogs::new(cx);
    test.cx.simulate_resize(gpui::size(px(640.), px(480.)));
    test.show(Some(&"many words\n".repeat(180)), &[]);
    let close = test.cx.debug_bounds("add-on-close").unwrap();
    assert!(close.bottom() <= px(480.) && close.right() <= px(640.), "{close:?}");
    test.click("add-on-close");
    assert!(test.cx.debug_bounds("add-on-close").is_none());
    test.show(None, &[]);
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("menus.add_on.done")]));
}

#[gpui::test]
fn stop_and_escape_end_the_work(cx: &mut TestAppContext) {
    let test = Dialogs::new(cx);
    for by_key in [false, true] {
        let is_stopped = Rc::new(Cell::new(false));
        test.cx.update(|window, cx| _ = working("Lines", is_stopped.clone(), window, cx));
        test.cx.run_until_parked();
        if by_key {
            test.cx.simulate_keystrokes("escape");
        } else {
            let at = test.cx.debug_bounds("add-on-stop").unwrap().center();
            test.cx.simulate_click(at, gpui::Modifiers::default());
        }
        test.cx.run_until_parked();
        assert!(is_stopped.get());
    }
}

#[gpui::test]
fn the_row_is_in_the_menu(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    install(&mut test, "Lines", serde_json::json!([{"id": "b", "name": "Any"}]));
    let file = test.file("a.txt");
    fs::write(&file, "x").unwrap();
    test.show(vec![file], folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.more").is_some());
    let more = test.sees("menus.more").unwrap().center();
    test.cx.simulate_click(more, gpui::Modifiers::default());
    test.cx.run_until_parked();
    assert!(test.sees("menus.add_ons").is_some());
}

#[test]
fn every_problem_has_its_own_words() {
    let codes = [
        "addon_slow",
        "addon_broken",
        "addon_failed",
        "addon_missing",
        "addon_too_new",
        "addon_online",
        "addon_no_folders",
        "addon_off",
    ];
    let mut words = codes.map(problem);
    assert!(words.iter().all(|words| !words.starts_with("menus.")));
    words.sort_unstable();
    assert!(words.windows(2).all(|two| two[0] != two[1]));
}
