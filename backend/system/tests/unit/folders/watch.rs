//! Checks of story M1-10 that need real folders.

use super::*;
use crate::folders::test_folder::TestFolder;
use std::{fs, sync::Arc, thread};

const LIMIT: Duration = Duration::from_secs(10);

/// Makes the changes, then collects updates until `enough`.
fn updates_after(folder: &Path, change: impl FnOnce(), enough: impl Fn(&[Update]) -> bool) -> Vec<Update> {
    let watch = FolderWatch::open(folder).unwrap();
    change();
    let mut updates = Vec::new();
    let stop = stop_after(LIMIT);
    let started = Instant::now();
    watch
        .run(&stop, &|| Duration::ZERO, &mut |update| {
            updates.push(update);
            if enough(&updates) {
                stop.set();
            }
        })
        .unwrap();
    assert!(started.elapsed() < LIMIT, "no such update came: {updates:?}");
    updates
}

/// A signal that sets itself, so that a failing test ends.
fn stop_after(limit: Duration) -> Arc<Signal> {
    let stop = Arc::new(Signal::new().unwrap());
    let later = stop.clone();
    thread::spawn(move || {
        if !later.wait(limit) {
            later.set();
        }
    });
    stop
}

/// The one update that joins everything `change` did, in a fixed order.
fn changes_after(folder: &Path, change: impl FnOnce()) -> Vec<String> {
    let updates = updates_after(folder, change, |updates| !updates.is_empty());
    let [Update::Changes(changes)] = &updates[..] else { panic!("{updates:?}") };
    let mut short: Vec<String> = changes
        .iter()
        .map(|change| match change {
            Change::Added(item) => format!("added {}", item.name),
            Change::Changed(item) => format!("changed {}", item.name),
            Change::Replaced(item) => format!("replaced {}", item.name),
            Change::Renamed { from, to } => format!("renamed {from} to {}", to.name),
            Change::Removed(name) => format!("removed {name}"),
        })
        .collect();
    short.sort();
    short
}

#[test]
fn added_changed_renamed_and_removed_are_told_apart() {
    let test = TestFolder::new();
    let [change, rename, remove, capitals] = ["change", "rename", "remove", "capitals"].map(|name| test.file(name));
    let changes = changes_after(&test.0, || {
        test.file("add. ");
        fs::create_dir(test.0.join("folder")).unwrap();
        fs::write(change, "longer than before").unwrap();
        fs::rename(rename, test.0.join("renamed")).unwrap();
        fs::remove_file(remove).unwrap();
        fs::rename(capitals, test.0.join("CAPITALS")).unwrap();
    });
    assert_eq!(
        changes,
        [
            "added add. ",
            "added folder",
            "changed change",
            "removed remove",
            "renamed capitals to CAPITALS",
            "renamed rename to renamed"
        ]
    );
}

#[test]
fn steps_on_the_way_are_not_shown() {
    let test = TestFolder::new();
    let (document, a) = (test.file("document"), test.file("a"));
    let changes = changes_after(&test.0, || {
        // How many programs save: write a new file, then swap it in.
        test.file("new");
        fs::rename(&document, test.0.join("old")).unwrap();
        fs::rename(test.0.join("new"), &document).unwrap();
        fs::remove_file(test.0.join("old")).unwrap();
        fs::rename(&a, test.0.join("b")).unwrap();
        fs::rename(test.0.join("b"), test.0.join("c")).unwrap();
        fs::remove_file(test.file("temporary")).unwrap();
    });
    // Names that came and went are only reported as gone, in case a list caught them.
    let shown: Vec<_> = changes.iter().filter(|change| !change.starts_with("removed")).collect();
    assert_eq!(shown, ["renamed a to c", "replaced document"]);
}

#[test]
fn a_row_seen_while_listing_goes_away_again() {
    let test = TestFolder::new();
    let changes = changes_after(&test.0, || {
        // The list may be read right here, between making the files and losing them.
        let (short, moved) = (test.file("short"), test.file("moved"));
        fs::remove_file(short).unwrap();
        fs::rename(moved, test.0.join("target")).unwrap();
    });
    assert_eq!(changes, ["added target", "removed moved", "removed short"]);
}

#[test]
fn a_name_taken_over_by_another_file_keeps_both_rows() {
    // Several rounds, because a map gives its entries in a different order each time.
    for _ in 0..10 {
        let test = TestFolder::new();
        let (a, b) = (test.file("a"), test.file("b"));
        let changes = changes_after(&test.0, || {
            fs::rename(&b, test.0.join("c")).unwrap();
            fs::rename(&a, &b).unwrap();
        });
        assert_eq!(changes, ["added c", "renamed a to b"]);
    }
}

#[test]
fn a_change_carries_the_new_size() {
    let test = TestFolder::new();
    let file = test.file("grows");
    let updates = updates_after(&test.0, || fs::write(file, "123456789").unwrap(), |updates| !updates.is_empty());
    assert!(
        matches!(&updates[0], Update::Changes(all) if matches!(&all[..], [Change::Changed(item)] if item.size == 9))
    );
}

#[test]
fn one_change_arrives_within_200_ms() {
    let test = TestFolder::new();
    let watch = FolderWatch::open(&test.0).unwrap();
    let stop = stop_after(LIMIT);
    let mut came = None;
    let started = thread::scope(|scope| {
        let late = scope.spawn(|| {
            thread::sleep(Duration::from_millis(60));
            test.file("late");
            Instant::now()
        });
        let mut on_update = |_| {
            came = Some(Instant::now());
            stop.set();
        };
        watch.run(&stop, &|| Duration::ZERO, &mut on_update).unwrap();
        late.join().unwrap()
    });
    let took = came.unwrap().duration_since(started);
    assert!(took < Duration::from_millis(200), "took {took:?}");
}

#[test]
fn many_changes_become_a_few_updates() {
    let test = TestFolder::new();
    let folder = test.0.clone();
    let watch = FolderWatch::open(&test.0).unwrap();
    let began = Instant::now();
    let writer = thread::spawn(move || {
        for number in 0..5000 {
            fs::write(folder.join(number.to_string()), "").unwrap();
        }
        for number in 0..5000 {
            fs::remove_file(folder.join(number.to_string())).unwrap();
        }
        fs::write(folder.join("last"), "").unwrap();
    });
    let stop = Arc::new(Signal::new().unwrap());
    let later = stop.clone();
    let end = thread::spawn(move || {
        writer.join().unwrap();
        thread::sleep(Duration::from_millis(500));
        later.set();
    });
    let mut count = 0;
    watch.run(&stop, &|| Duration::ZERO, &mut |_| count += 1).unwrap();
    end.join().unwrap();
    let most = began.elapsed().as_millis() / JOIN.as_millis() + 1;
    println!("10,000 changes in {:?} became {count} updates", began.elapsed());
    assert!((1..=most).contains(&count), "{count} updates");
}

#[test]
fn too_many_changes_ask_for_a_new_list() {
    let test = TestFolder::new();
    let long = "n".repeat(200);
    let many = || (0..600).for_each(|number| _ = test.file(&format!("{long}{number}")));
    let updates = updates_after(&test.0, many, |updates| updates.contains(&Update::ListAgain));
    assert_eq!(updates, [Update::ListAgain]);
    // The watch still works afterwards.
    assert_eq!(changes_after(&test.0, || _ = test.file("after")), ["added after"]);
}

#[test]
fn a_folder_that_goes_away_is_reported() {
    for remove in [true, false] {
        let test = TestFolder::new();
        let folder = test.0.join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("file"), "").unwrap();
        let watch = FolderWatch::open(&folder).unwrap();
        if remove {
            fs::remove_dir_all(&folder).unwrap();
        } else {
            // What moving it to the Recycle Bin does.
            fs::rename(&folder, test.0.join("elsewhere")).unwrap();
        }
        let started = Instant::now();
        assert_eq!(
            watch.run(&stop_after(LIMIT), &|| Duration::ZERO, &mut |_| {}),
            Err(FolderError::NotFound),
            "{remove}"
        );
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}

#[test]
fn a_folder_made_again_with_the_same_name_is_not_the_watched_one() {
    let test = TestFolder::new();
    let folder = test.0.join("folder");
    fs::create_dir(&folder).unwrap();
    let watch = FolderWatch::open(&folder).unwrap();
    fs::remove_dir(&folder).unwrap();
    fs::create_dir(&folder).unwrap();
    assert_eq!(watch.run(&stop_after(LIMIT), &|| Duration::ZERO, &mut |_| {}), Err(FolderError::NotFound));
}

#[test]
fn it_stops_when_asked_and_lets_go_of_the_folder() {
    let test = TestFolder::new();
    let watch = FolderWatch::open(&test.0).unwrap();
    let started = Instant::now();
    watch.run(&stop_after(Duration::from_millis(80)), &|| Duration::ZERO, &mut |_| {}).unwrap();
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    // Dropping a watch that never ran must not wait for a change.
    drop(FolderWatch::open(&test.0).unwrap());
    fs::remove_dir(&test.0).unwrap();
}

#[test]
fn a_missing_folder_cannot_be_watched() {
    let test = TestFolder::new();
    assert_eq!(FolderWatch::open(&test.0.join("missing")).err(), Some(FolderError::NotFound));
}

#[test]
fn moving_an_open_folder_later_is_noticed_and_moving_its_neighbour_is_not() {
    let test = TestFolder::new();
    let (folder, neighbour) = (test.0.join("folder"), test.0.join("neighbour"));
    fs::create_dir(&folder).unwrap();
    fs::create_dir(&neighbour).unwrap();
    let watch = FolderWatch::open(&folder).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(50));
            fs::rename(&neighbour, test.0.join("other")).unwrap();
            thread::sleep(Duration::from_millis(200));
            fs::rename(&folder, test.0.join("elsewhere")).unwrap();
        });
        let started = Instant::now();
        assert_eq!(watch.run(&stop_after(LIMIT), &|| Duration::ZERO, &mut |_| {}), Err(FolderError::NotFound));
        assert!((250..1000).contains(&started.elapsed().as_millis()), "{:?}", started.elapsed());
    });
}

#[test]
fn a_folder_that_takes_long_to_show_again_gets_fewer_updates() {
    let folder = TestFolder::new();
    let watch = FolderWatch::open(&folder.0).unwrap();
    let file = folder.0.join("grows.txt");
    let writer = std::thread::spawn(move || {
        for size in 1..=40 {
            fs::write(&file, "x".repeat(size)).unwrap();
            std::thread::sleep(Duration::from_millis(25));
        }
    });
    let (stop, started, mut updates) = (stop_after(LIMIT), Instant::now(), 0);
    let is_last = |update: &Update| match update {
        Update::Changes(changes) => matches!(&changes[..], [Change::Changed(item)] if item.size == 40),
        Update::Below(_) | Update::ListAgain => false,
    };
    let mut on_update = |update| {
        updates += 1;
        if is_last(&update) {
            stop.set();
        }
    };
    watch.run(&stop, &|| Duration::from_millis(700), &mut on_update).unwrap();
    writer.join().unwrap();
    let most = 2 + started.elapsed().as_millis() / 700;
    assert!(started.elapsed() < LIMIT && updates <= most, "{updates} updates in {:?}", started.elapsed());
}

#[test]
fn changes_in_folders_below_come_with_their_folder() {
    let test = TestFolder::new();
    fs::create_dir_all(test.0.join("one/two")).unwrap();
    let old = test.0.join("one/two/old.txt");
    fs::write(&old, "").unwrap();
    let watch = FolderWatch::open_below(&test.0).unwrap();
    fs::rename(&old, test.0.join("one/two/NEW.txt")).unwrap();
    fs::write(test.0.join("one/made.txt"), "").unwrap();
    // Another watch tells about this one.
    fs::write(test.0.join("top.txt"), "").unwrap();
    let stop = stop_after(LIMIT);
    let mut found = Vec::new();
    watch
        .run(&stop, &|| Duration::ZERO, &mut |update| {
            let Update::Below(changes) = update else { panic!("{update:?}") };
            found.extend(changes);
            if found.iter().any(|(_, change)| matches!(change, Change::Added(_))) {
                stop.set();
            }
        })
        .unwrap();
    assert!(found.iter().all(|(folder, _)| folder.starts_with("one")), "{found:?}");
    let has = |folder: &str, fits: &dyn Fn(&Change) -> bool| {
        found.iter().any(|(other, change)| other == Path::new(folder) && fits(change))
    };
    assert!(has(
        "one/two",
        &|change| matches!(change, Change::Renamed { from, to } if from == "old.txt" && to.name == "NEW.txt")
    ));
    assert!(has("one", &|change| matches!(change, Change::Added(item) if item.name == "made.txt")));
}
