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

fn from<'a>() -> From<'a> {
    static NOW: std::sync::LazyLock<Situation> = std::sync::LazyLock::new(Situation::default);
    From {
        words: None,
        now: &NOW,
        own: &[],
        has_apps: true,
        has_pages: true,
        apps: &[],
        files: &[],
        lists: &[],
        recent: &[],
        often: &[],
        workspaces: &[],
        is_waiting: false,
    }
}

fn list(typed: &str, apps: &[App], files: &[Found]) -> Vec<String> {
    let words = Words::parse(typed);
    let rows = rows(&From { words: words.as_ref(), apps, files, ..from() });
    rows.iter().map(|row| row.choice().map_or("-", Choice::name).to_owned()).collect()
}

#[test]
fn exact_names_come_first_then_names_that_start_so() {
    let apps = ["A sound app", "Sound recorder"].map(app);
    assert_eq!(list("sound", &apps, &[]), ["-", "Sound", "-", "Sound recorder", "A sound app"]);
    // A file with exactly this name comes before a page that only starts with it.
    assert_eq!(list("mouse", &[], &[file("mouse.txt")]), ["-", "mouse.txt", "-", "Mouse and touchpad"]);
    // The whole name of a command comes before a file that has these words only without its ending.
    assert_eq!(list("undo", &[], &[file("undo.rs")])[..2], ["-", "Undo"]);
}

#[test]
fn a_group_alone_shows_everything_in_it() {
    let apps: Vec<App> = (0..9).map(|number| app(&format!("zq{number}"))).collect();
    assert_eq!(list("zq", &apps, &[file("zq")]).len(), 2 + FEW + 1);
    assert_eq!(list("type:app zq", &apps, &[file("zq")]).len(), 1 + 9);
    assert_eq!(list("type:setting", &apps, &[]).len(), 1 + SETTINGS_PAGES.len());
}

#[test]
fn a_filter_leaves_only_what_can_fit_it() {
    let (apps, files) = ([app("zq")], [file("zq.png")]);
    assert_eq!(list("zq changed:week", &apps, &files), ["-", "zq.png"]);
    assert_eq!(list("text:zq", &apps, &files), ["-", "zq.png"]);
    assert_eq!(list("type:photo", &apps, &files), ["-", "zq.png"]);
    for kind in Kind::CHIPS {
        let words = Words::parse(&format!("type:{}", kind.typed().unwrap())).unwrap();
        assert_eq!((Kind::of(words.wanted().unwrap()), Kind::only(&words)), (Some(kind), Some(kind)));
    }
}

#[test]
fn nothing_typed_shows_a_few_of_each_group() {
    let recent = ["one", "two", "three"].map(SharedString::from);
    let often = ["four", "five", "six"].map(|name| Choice::App(app(name)));
    let workspaces = ["Work".into()];
    let start = From { apps: &[app("x")], recent: &recent, often: &often, workspaces: &workspaces, ..from() };
    let names = |rows: Vec<Row>| -> Vec<String> {
        rows.iter().map(|row| row.choice().map_or("-", Choice::name).to_owned()).collect()
    };
    let commands = ["-", t("action.open_settings"), t("action.open_terminal")];
    assert_eq!(names(rows(&start)), [&["-", "one", "two", "-", "four", "five"][..], &commands].concat());
    assert_eq!(names(rows(&from())), commands);
    assert!(rows(&start).iter().all(|row| !matches!(row, Row::Title(_, Some(_)))));
}

#[test]
fn commands_that_can_run_come_first() {
    let words = Words::parse("tab");
    let rows = rows(&From { words: words.as_ref(), ..from() });
    let commands: Vec<&Choice> =
        rows.iter().filter_map(Row::choice).filter(|choice| matches!(choice, Choice::Command(..))).collect();
    assert!(commands.len() > 1 && commands.is_sorted_by_key(|choice| choice.is_blocked()));
}

#[test]
fn files_and_folders_are_groups_and_a_long_one_tells_how_many_there_are() {
    let mut files: Vec<Found> = (0..20).map(|number| file(&format!("zq{number}"))).collect();
    files[3].item.kind = ItemKind::Folder;
    let words = Words::parse("zq");
    let from = From { words: words.as_ref(), files: &files, ..from() };
    let titles = |rows: Vec<Row>| {
        let title = |row: &Row| if let Row::Title(kind, all) = row { Some((*kind, *all)) } else { None };
        rows.iter().filter_map(title).collect::<Vec<_>>()
    };
    let all = rows(&from);
    assert_eq!(all.len(), 1 + FEW_FILES + 1 + 1);
    assert_eq!(titles(all), [(Kind::Files, Some(19)), (Kind::Folders, None)]);
    let only_files = Words::parse("type:file zq");
    let alone = rows(&From { words: only_files.as_ref(), ..from });
    assert_eq!((alone.len(), titles(alone)), (20, vec![(Kind::Files, None)]));
}

#[test]
fn what_was_used_before_comes_first_while_nothing_is_typed() {
    let (recent, often) = (["zq".into()], [Choice::App(app("two"))]);
    let start = rows(&From { recent: &recent, often: &often, ..from() });
    let names: Vec<_> = start.iter().take(4).map(|row| row.choice().map_or("-", Choice::name)).collect();
    assert_eq!(names, ["-", "zq", "-", "two"]);
    let words = Words::parse("zq");
    assert!(rows(&From { words: words.as_ref(), recent: &recent, often: &often, ..from() }).is_empty());
}

#[test]
fn placeholders_stand_for_files_that_are_not_here_yet() {
    let words = Words::parse("zq");
    let count = |from: &From| rows(from).iter().filter(|row| matches!(row, Row::Waiting(_))).count();
    let slow = From { words: words.as_ref(), is_waiting: true, ..from() };
    assert_eq!(count(&slow), WAITING);
    assert_eq!(count(&From { files: &[file("zq")], ..slow }), 0);
}

#[test]
fn own_commands_are_found_by_name_and_say_what_they_miss() {
    let own = ["{items}", ""].map(|arguments| OwnCommand {
        name: format!("zq pack{arguments}"),
        program: "tool".into(),
        arguments: arguments.into(),
    });
    let blocked = |now: Situation| {
        let words = Words::parse("zq");
        let rows = rows(&From { words: words.as_ref(), own: &own, now: &now, ..from() });
        let own = |row: &Row| match row.choice() {
            Some(Choice::Own(command, needs)) => Some((command.arguments.clone(), *needs)),
            _ => None,
        };
        rows.iter().filter_map(own).collect::<Vec<_>>()
    };
    let (some, none) = (|needs| ("{items}".to_owned(), needs), |needs| (String::new(), needs));
    assert_eq!(blocked(Situation::default()), [some(Some(Needs::Folder)), none(Some(Needs::Folder))]);
    let in_folder = Situation { in_folder: true, ..Situation::default() };
    // What can run comes first.
    assert_eq!(blocked(in_folder), [none(None), some(Some(Needs::Selection))]);
}
