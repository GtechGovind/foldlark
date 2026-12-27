use super::*;
use backend_core::items::Item;

fn file(name: &str) -> Found {
    let item = Item {
        name: name.into(),
        kind: ItemKind::File,
        size: 1,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    };
    Found { path: name.into(), item, rank: 0 }
}

fn app(name: &str) -> App {
    App { name: name.into(), launch_id: name.into() }
}

fn list(typed: &str, only: Option<Kind>, apps: &[App], files: &[Found]) -> Vec<String> {
    let rows = rows(Words::parse(typed).as_ref(), only, &Situation::default(), apps, files);
    rows.iter().map(|row| row.choice().map_or("-", Choice::name).to_owned()).collect()
}

#[test]
fn exact_names_come_first_then_names_that_start_so() {
    let apps = ["A sound app", "Sound recorder"].map(app);
    assert_eq!(list("sound", None, &apps, &[]), ["-", "Sound", "-", "Sound recorder", "A sound app"]);
    // A file with exactly this name comes before a page that only starts with it.
    assert_eq!(list("mouse", None, &[], &[file("mouse.txt")]), ["-", "mouse.txt", "-", "Mouse and touchpad"]);
}

#[test]
fn a_group_alone_shows_everything_in_it() {
    let apps: Vec<App> = (0..9).map(|number| app(&format!("zq{number}"))).collect();
    assert_eq!(list("zq", None, &apps, &[file("zq")]).len(), 2 + FEW + 1);
    assert_eq!(list("zq", Some(Kind::Apps), &apps, &[file("zq")]).len(), 1 + 9);
    assert_eq!(list("", Some(Kind::Pages), &apps, &[]).len(), 1 + SETTINGS_PAGES.len());
}

#[test]
fn nothing_typed_lists_the_commands_and_those_that_can_run_come_first() {
    let rows = rows(None, None, &Situation::default(), &[app("x")], &[]);
    let commands: Vec<&Choice> = rows.iter().filter_map(Row::choice).collect();
    assert_eq!(commands.len(), ACTIONS.len() - 1);
    assert!(commands.is_sorted_by_key(|choice| choice.is_blocked()));
    assert!(commands[commands.len() - 1].is_blocked());
}
