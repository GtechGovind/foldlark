use std::{cell::RefCell, path::PathBuf};

use super::{
    tests::{ago, app, edited, known, never, now, opened, rank_all, visited, with},
    *,
};

#[test]
fn never_suggest_works_for_each_kind_and_can_be_undone() {
    let history = [
        with("Reader", opened(r"C:\Private\Deep\letter.PDF", now())),
        opened(r"C:\Private notes\open.txt", now()),
        visited(r"C:\Private\Deep", now()),
        visited(r"C:\Private", now()),
    ];
    let apps = [app("Reader", Some(now()))];
    let seen = |rules: &NeverSuggest| {
        let home = rank_all(&Known { apps: &apps, ..known(&history, rules) });
        (home.files.len(), home.folders.len(), home.apps.len())
    };
    let nothing = NeverSuggest::default();
    assert_eq!(seen(&nothing), (2, 3, 1));
    for (rule, left) in [
        (Never::Item(r"c:\private\deep\LETTER.pdf".into()), (1, 3, 1)),
        (Never::Item(r"C:\Private".into()), (2, 2, 1)),
        (Never::Folder(r"\\?\C:\private\".into()), (1, 1, 1)),
        (Never::Folder("c:/Private".into()), (1, 1, 1)),
        (Never::App("reader".into()), (2, 3, 0)),
        (Never::FileType(".pdf".into()), (1, 3, 1)),
    ] {
        let mut rules = never(rule.clone());
        assert_eq!(seen(&rules), left, "{rule:?}");
        rules.add(rule.clone());
        assert_eq!(rules.rules().len(), 1);
        rules.remove(&rule);
        assert_eq!(seen(&rules), (2, 3, 1), "{rule:?}");
    }
}

#[test]
fn folder_rules_hold_for_network_drive_and_foreign_names() {
    for (rule, path) in [
        (r"\\server\share", r"\\?\UNC\Server\Share\a.txt"),
        (r"C:\", r"c:\a.txt"),
        (r"C:\ÄRGER", r"C:\ärger\Ünter\a.txt"),
    ] {
        let home = rank_all(&known(&[opened(path, now())], &never(Never::Folder(rule.into()))));
        assert_eq!(home, Suggestions::default(), "{path}");
    }
}

#[test]
fn files_of_programs_are_never_suggested() {
    for path in [r"C:\Users\Me\.tool.json", r"C:\Users\Me\.ssh\config"] {
        let home = rank_all(&known(&[opened(path, now())], &NeverSuggest::default()));
        assert_eq!(home, Suggestions::default(), "{path}");
    }
}

#[test]
fn an_excluded_folder_is_not_named_counted_or_even_looked_at() {
    let history = [
        with("Writer", edited(r"C:\Work\Secret\plan.docx", now())),
        with("Writer", edited(r"C:\Work\report.docx", ago(1, 9))),
    ];
    let apps = [app("Writer", None)];
    let looked_at = RefCell::new(Vec::new());
    let look = |path: &Path| {
        looked_at.borrow_mut().push(path.to_owned());
        true
    };
    let rules = never(Never::Folder(r"C:\Work\Secret".into()));
    let home = rank(&Known { apps: &apps, ..known(&history, &rules) }, &look, &|| false).unwrap();
    assert_eq!(home.apps[0].reason, Reason::UsedWithThisProject(r"C:\Work".into()));
    assert_eq!(*looked_at.borrow(), [PathBuf::from(r"C:\Work\report.docx"), r"C:\Work".into()]);

    // Only the folder itself is excluded: its files stay, but no reason may name it.
    let rules = never(Never::Item(r"C:\Work\Secret".into()));
    let home = rank_all(&Known { apps: &apps, ..known(&history, &rules) });
    assert_eq!(home.files.len(), 2);
    assert_eq!(home.apps[0].reason, Reason::Opened(When::Today));
    assert_eq!(home.folders.len(), 1);
}

#[test]
fn an_empty_pin_or_rule_does_not_reach_every_network_folder() {
    let history = [opened(r"\\server\share\a.txt", ago(20, 9))];
    let rules = never(Never::Folder(PathBuf::new()));
    let home = rank_all(&Known { pins: &[PathBuf::new()], ..known(&history, &rules) });
    assert_eq!(home.files[0].reason, Reason::Opened(When::DaysAgo(20)));
}
