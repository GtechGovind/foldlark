use std::{
    cell::Cell,
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use super::*;

const HOUR: u64 = 3600;

/// Midnight at the start of an invented today.
fn midnight() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(20_000 * 24 * HOUR)
}

/// 15:00 today.
pub(super) fn now() -> SystemTime {
    midnight() + Duration::from_secs(15 * HOUR)
}

/// A time on an earlier day. `ago(1, 9)` is yesterday at 9:00.
pub(super) fn ago(days: u64, hour: u64) -> SystemTime {
    midnight() - Duration::from_secs(days * 24 * HOUR) + Duration::from_secs(hour * HOUR)
}

pub(super) fn opened(path: &str, time: SystemTime) -> Use {
    Use { path: path.into(), kind: ItemKind::File, action: UseAction::Opened, time, app: None }
}

pub(super) fn edited(path: &str, time: SystemTime) -> Use {
    Use { action: UseAction::Edited, ..opened(path, time) }
}

pub(super) fn visited(path: &str, time: SystemTime) -> Use {
    Use { kind: ItemKind::Folder, ..opened(path, time) }
}

pub(super) fn with(app: &str, one: Use) -> Use {
    Use { app: Some(app.into()), ..one }
}

pub(super) fn app(id: &str, last_used: Option<SystemTime>) -> AppUse {
    AppUse { id: id.into(), last_used }
}

pub(super) fn never(rule: Never) -> NeverSuggest {
    let mut rules = NeverSuggest::default();
    rules.add(rule);
    rules
}

/// What we know when there is only a history.
pub(super) fn known<'a>(history: &'a [Use], never: &'a NeverSuggest) -> Known<'a> {
    Known { history, windows_recent: &[], pins: &[], apps: &[], never, now: now(), today_started: midnight() }
}

pub(super) fn rank_all(known: &Known) -> Suggestions {
    rank(known, &|_| true, &|| false).unwrap()
}

fn rank_history(history: &[Use]) -> Suggestions {
    rank_all(&known(history, &NeverSuggest::default()))
}

fn file_names(home: &Suggestions) -> Vec<&str> {
    home.files.iter().map(|file| file.what.to_str().unwrap()).collect()
}

/// A designer's invented two weeks: one report in progress, a daily timesheet, and noise.
fn two_weeks() -> Vec<Use> {
    let mut all = Vec::new();
    for day in 1..14 {
        all.push(opened(r"C:\Work\timesheet.xlsx", ago(day, 9)));
        for number in 0..6 {
            all.push(opened(&format!(r"C:\Downloads\day{day}-{number}.pdf"), ago(day, 11 + number)));
        }
    }
    for day in 1..5 {
        all.push(with("Writer", edited(r"C:\Work\Harbour\report.docx", ago(day, 16))));
        all.push(visited(r"C:\Work\Harbour", ago(day, 15)));
    }
    all.push(opened(r"C:\Work\Harbour\photo.png", ago(2, 10)));
    all.push(edited(r"C:\Old\plan.docx", ago(13, 10)));
    all
}

#[test]
fn the_wanted_files_are_in_the_first_five() {
    let home = rank_history(&two_weeks());
    let first_five = &file_names(&home)[..5];
    assert_eq!(home.files[0].what, PathBuf::from(r"C:\Work\timesheet.xlsx"));
    assert_eq!(home.files[0].reason, Reason::OpenedOften(13));
    assert!(first_five.contains(&r"C:\Work\Harbour\report.docx"));
    let report = home.files.iter().find(|file| file.what.ends_with("report.docx")).unwrap();
    assert_eq!(report.reason, Reason::Edited(When::Yesterday));
    assert_eq!(home.folders[0].what, PathBuf::from(r"C:\Work\Harbour"));
}

#[test]
fn days_are_the_users_days_and_not_24_hours() {
    let second = Duration::from_secs(1);
    for (time, when) in [
        (now(), When::Today),
        (midnight(), When::Today),
        (midnight() - second, When::Yesterday),
        (ago(1, 0), When::Yesterday),
        (ago(1, 0) - second, When::DaysAgo(2)),
        (ago(29, 0), When::DaysAgo(29)),
        (ago(30, 23), When::Earlier),
        (UNIX_EPOCH, When::Earlier),
    ] {
        assert_eq!(rank_history(&[edited(r"C:\a.txt", time)]).files[0].reason, Reason::Edited(when));
        assert_eq!(rank_history(&[opened(r"C:\a.txt", time)]).files[0].reason, Reason::Opened(when));
    }
}

#[test]
fn often_means_different_days_and_is_not_doubled_by_windows_own_list() {
    let many_today: Vec<_> = (0..14).map(|hour| opened(r"C:\a.txt", ago(0, hour))).collect();
    assert_eq!(rank_history(&many_today).files[0].reason, Reason::Opened(When::Today));

    let days: Vec<_> = (4..12).map(|day| opened(r"C:\a.txt", ago(day, 9))).collect();
    let rules = NeverSuggest::default();
    let home = rank_all(&Known { windows_recent: &days, ..known(&days, &rules) });
    assert_eq!(home.files[0].reason, Reason::OpenedOften(8));
}

#[test]
fn the_same_input_gives_the_same_order_even_when_shuffled() {
    let mut history = two_weeks();
    // Equal in every way but the name.
    history.extend((0..5).map(|number| opened(&format!(r"C:\same{number}.txt"), ago(0, 14))));
    let first = rank_history(&history);
    for _ in 0..20 {
        history.rotate_left(17);
        assert_eq!(rank_history(&history), first);
    }
    let same: Vec<_> = file_names(&first).into_iter().filter(|name| name.contains("same")).collect();
    assert!(same.len() > 1 && same.is_sorted());
}

#[test]
fn deleted_and_moved_files_make_room_for_the_next() {
    let history: Vec<_> = (0..40).map(|number| opened(&format!(r"C:\{number:02}.txt"), ago(number, 9))).collect();
    let rules = NeverSuggest::default();
    let is_even =
        |path: &Path| path.file_stem().is_none_or(|name| name.to_str().unwrap().parse::<u32>().unwrap() % 2 == 0);
    let home = rank(&known(&history, &rules), &is_even, &|| false).unwrap();
    assert_eq!(home.files.len(), MOST_SUGGESTIONS);
    assert!(home.files.iter().all(|file| is_even(&file.what)));
    assert_eq!(home.files[1].what, PathBuf::from(r"C:\02.txt"));
}

#[test]
fn works_without_our_history_without_windows_list_and_without_anything() {
    let rules = NeverSuggest::default();
    let pins = [PathBuf::from(r"C:\Work")];
    let apps = [app("Unused", None)];
    let home = rank_all(&Known { pins: &pins, apps: &apps, ..known(&[], &rules) });
    assert_eq!(home, Suggestions::default());

    let recent = two_weeks();
    let from_windows = rank_all(&Known { windows_recent: &recent, ..known(&[], &rules) });
    assert_eq!(from_windows, rank_history(&recent));
}

#[test]
fn times_in_the_future_do_no_harm() {
    let year = Duration::from_secs(365 * 24 * HOUR);
    let home = rank_history(&[
        edited(r"C:\future.txt", now() + year),
        opened(r"C:\both.txt", now() + year),
        opened(r"C:\both.txt", ago(1, 9)),
        opened(r"C:\slack.txt", now() + Duration::from_secs(30)),
    ]);
    assert_eq!(file_names(&home), [r"C:\slack.txt", r"C:\both.txt", r"C:\future.txt"]);
    assert_eq!(home.files[0].reason, Reason::Opened(When::Today));
    assert_eq!(home.files[1].reason, Reason::Opened(When::Yesterday));
    assert_eq!(home.files[2].reason, Reason::Edited(When::Earlier));
}

#[test]
fn a_clock_set_back_keeps_the_latest_files_first() {
    let history: Vec<_> = (0..5).map(|day| opened(&format!(r"C:\{day}.txt"), ago(day, 9))).collect();
    let rules = NeverSuggest::default();
    let past = now() - Duration::from_secs(400 * 24 * HOUR);
    // The start of today is still the old one here, which must not matter either.
    let home = rank_all(&Known { now: past, ..known(&history, &rules) });
    assert_eq!(file_names(&home), [r"C:\0.txt", r"C:\1.txt", r"C:\2.txt", r"C:\3.txt", r"C:\4.txt"]);
    assert_eq!(home.files[0].reason, Reason::Opened(When::Earlier));
}

#[test]
fn pins_are_not_repeated_but_lift_what_is_inside() {
    let history = [
        opened(r"C:\Work\pinned.txt", ago(0, 9)),
        opened(r"C:\Work\Deep\old.txt", ago(20, 10)),
        opened(r"C:\Workshop\old.txt", ago(20, 11)),
    ];
    let pins = [r"C:\Work\pinned.txt".into(), r"c:\work\".into()];
    let rules = NeverSuggest::default();
    let home = rank_all(&Known { pins: &pins, ..known(&history, &rules) });
    assert_eq!(file_names(&home), [r"C:\Work\Deep\old.txt", r"C:\Workshop\old.txt"]);
    assert_eq!(home.files[0].reason, Reason::InPinnedFolder);
    assert_eq!(home.files[1].reason, Reason::Opened(When::DaysAgo(20)));
    assert!(home.folders.is_empty());
}

#[test]
fn a_folder_counts_the_files_used_inside_it() {
    let mut history: Vec<_> = (0..4).map(|number| edited(&format!(r"C:\Busy\{number}.txt"), ago(1, 9))).collect();
    history.push(edited(r"C:\Busy\0.txt", ago(2, 9)));
    history.push(edited(r"C:\Busy\long ago.txt", ago(9, 9)));
    history.push(visited(r"C:\Seen", ago(0, 9)));
    let home = rank_history(&history);
    assert_eq!(home.folders[0].reason, Reason::Opened(When::Today));
    assert_eq!(home.folders[1].reason, Reason::FilesUsedInside(4));
}

#[test]
fn an_app_used_with_the_current_project_comes_first() {
    let history = [
        with("writer", edited(r"C:\Work\report.docx", ago(0, 14))),
        with("Removed app", opened(r"C:\Work\report.docx", ago(0, 14))),
        with("Player", opened(r"C:\Music\song.mp3", ago(3, 14))),
    ];
    let apps = [app("Player", Some(now())), app("Writer", None), app("Unused", None)];
    let rules = NeverSuggest::default();
    let home = rank_all(&Known { apps: &apps, ..known(&history, &rules) });
    let expected = [
        Suggestion { what: "Writer".to_owned(), reason: Reason::UsedWithThisProject(r"C:\Work".into()) },
        Suggestion { what: "Player".to_owned(), reason: Reason::Opened(When::Today) },
    ];
    assert_eq!(home.apps, expected);
}

#[test]
fn it_stops_when_asked_even_while_looking_at_disks() {
    let (history, rules) = (two_weeks(), NeverSuggest::default());
    assert_eq!(rank(&known(&history, &rules), &|_| true, &|| true), None);
    let looks = Cell::new(0);
    let look = |_: &Path| {
        looks.set(looks.get() + 1);
        false
    };
    assert_eq!(rank(&known(&history, &rules), &look, &|| looks.get() == 3), None);
    assert_eq!(looks.get(), 3);
}

#[test]
fn twenty_thousand_uses_rank_in_time() {
    let history: Vec<_> = (0..20_000)
        .map(|number| {
            let path =
                format!(r"C:\Users\someone\Documents\Project {}\Part {}\file {number}.docx", number % 300, number % 7);
            with("App 5", edited(&path, ago(number % 60, number % 24)))
        })
        .collect();
    let mut rules = never(Never::FileType("tmp".into()));
    rules.add(Never::Folder(r"C:\Users\someone\Documents\Project 7".into()));
    let apps: Vec<_> = (0..300).map(|number| app(&format!("App {number}"), Some(ago(number, 9)))).collect();
    let pins = [PathBuf::from(r"C:\Users\someone\Documents\Project 9")];
    let known = Known { apps: &apps, pins: &pins, ..known(&history, &rules) };
    // Other programs can slow down one run, so the best of five counts.
    let times: Vec<_> = (0..5)
        .map(|_| {
            let started = std::time::Instant::now();
            assert_eq!(rank_all(&known).files.len(), MOST_SUGGESTIONS);
            started.elapsed()
        })
        .collect();
    let took = *times.iter().min().unwrap();
    println!("20,000 uses ranked in {times:?}");
    // The promise is for the shipped program. A debug build is many times slower.
    assert!(cfg!(debug_assertions) || took < Duration::from_millis(50), "{took:?}");
}

#[test]
fn a_folder_spelled_in_two_ways_is_always_shown_the_same() {
    let history = [edited(r"C:\Work\a.txt", now()), edited(r"c:\WORK\b.txt", now()), edited("c:/work/c.txt", now())];
    for _ in 0..20 {
        let home = rank_history(&history);
        assert_eq!(home.folders.len(), 1);
        assert_eq!(home.folders[0].what.to_str(), Some(r"C:\Work"));
    }
}

#[test]
fn a_changed_folder_is_not_called_opened() {
    let changed = Use { action: UseAction::Edited, ..visited(r"C:\Work", now()) };
    assert_eq!(rank_history(&[changed]).folders[0].reason, Reason::Edited(When::Today));
}
