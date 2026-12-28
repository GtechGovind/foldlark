use super::{
    super::tests::{ago, app, edited, known, never, opened},
    *,
};
use crate::home::{Fits, Never, NeverSuggest, Use, rank};

fn minutes(time: SystemTime, minutes: u64) -> SystemTime {
    time + Duration::from_secs(minutes * 60)
}

fn together(known: &Known) -> Vec<Together> {
    rank(known, &|path| !path.ends_with("gone"), &|| false).unwrap().together
}

fn names(one: &Together) -> Vec<&str> {
    one.files.iter().filter_map(|file| file.file_name()?.to_str()).chain(one.apps.iter().map(String::as_str)).collect()
}

/// Work on two projects, and an evening with files from two places and an app.
fn days() -> Vec<Use> {
    vec![
        opened(r"C:\work\garden\plan", ago(3, 9)),
        edited(r"C:\work\garden\list", minutes(ago(3, 9), 90)),
        opened(r"C:\work\garden\old", ago(9, 9)),
        opened(r"C:\work\roof\offer", ago(2, 10)),
        opened(r"C:\work\roof\photo", minutes(ago(2, 10), 5)),
        opened(r"C:\Users\me\Downloads\one", ago(2, 12)),
        opened(r"C:\Users\me\Downloads\two", minutes(ago(2, 12), 1)),
        opened(r"C:\music\song", ago(1, 20)),
        opened(r"C:\notes\diary", minutes(ago(1, 20), 10)),
    ]
}

#[test]
fn what_was_open_last_and_the_projects_can_be_opened_again() {
    let (history, never) = (days(), NeverSuggest::default());
    let apps = [app("Player", Some(minutes(ago(1, 20), 12))), app("Other", Some(ago(5, 1)))];
    let plain = [r"C:\Users\me\Downloads".into()];
    let fits = Some(Fits { devices: &[], plain: &plain });
    let found = together(&Known { apps: &apps, fits, ..known(&history, &never) });
    let shown: Vec<_> = found.iter().map(names).collect();
    assert_eq!(shown, [vec!["diary", "song", "Player"], vec!["photo", "offer"], vec!["list", "plan"]]);
    assert_eq!(found[1].project.as_deref(), Some(Path::new(r"C:\work\roof")));
    assert_eq!(found[0].project, None);
}

#[test]
fn hidden_and_gone_files_are_not_opened_again() {
    let never = never(Never::Folder(r"C:\work\roof".into()));
    let mut history = days();
    history.push(opened(r"C:\work\garden\gone", minutes(ago(3, 9), 91)));
    let found = together(&Known { fits: Some(Fits::default()), ..known(&history, &never) });
    assert!(found.iter().all(|one| !names(one).iter().any(|name| ["gone", "photo", "offer"].contains(name))));
    // One file alone is no project, and a time in the future says nothing.
    let history = [opened(r"C:\a\one", ago(1, 9)), opened(r"C:\a\two", minutes(ago(0, 23), 600))];
    let never = NeverSuggest::default();
    assert_eq!(together(&Known { fits: Some(Fits::default()), ..known(&history, &never) }), []);
}

#[test]
fn a_file_opened_ten_times_is_one_file() {
    let history: Vec<_> = (0..10)
        .flat_map(|at| ["one", "two"].map(|name| opened(&format!(r"C:\a\{name}"), minutes(ago(1, 9), at))))
        .collect();
    let never = NeverSuggest::default();
    let found = together(&Known { fits: Some(Fits::default()), ..known(&history, &never) });
    assert_eq!(found.iter().map(names).collect::<Vec<_>>(), [["one", "two"]]);
}
