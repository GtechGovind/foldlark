use std::{
    fs,
    time::{Duration, SystemTime},
};

use backend_core::operations::{
    download::Download,
    sync::{Action, choose},
};

use super::*;
use crate::operations::{
    Question, Reply, Task,
    test_place::{Place, Ran},
};

/// Two folders without a Recycle Bin, as on a USB drive.
struct Two {
    /// Dropped first, because it holds the database that lies in `place`.
    sync: Sync,
    place: Place,
}

impl Two {
    fn new() -> Self {
        let place = Place::new();
        place.folder("l");
        place.folder("r");
        Self { sync: Sync::new(&place.operations.shared), place }
    }

    fn look(&self, way: Way) -> Planning {
        let running = self.sync.plan(self.place.path("l"), self.place.path("r"), way).unwrap();
        loop {
            match running.next_blocking().unwrap() {
                Planning::Looking(_) => {}
                last => return last,
            }
        }
    }

    fn plan(&self, way: Way) -> Plan {
        match self.look(way) {
            Planning::Ready(plan) => plan,
            other => panic!("{other:?}"),
        }
    }

    fn run(&self, plan: Plan) -> Ran {
        self.place.run_with(Task::Sync { folders: plan.folders, changes: plan.changes }, |_| Reply::No)
    }

    fn sync(&self, way: Way) -> Ran {
        self.run(self.plan(way))
    }

    /// Writes a file as if some hours had gone by.
    fn write(&self, name: &str, text: &str, hours: u64) {
        let path = self.place.file(name, text);
        let time = SystemTime::now() + Duration::from_secs(hours * 3600);
        fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    fn trees(&self) -> [Vec<String>; 2] {
        [self.place.tree("l"), self.place.tree("r")]
    }
}

#[test]
fn both_sides_get_the_changes_of_the_other_one_and_then_there_is_nothing_to_do() {
    let two = Two::new();
    two.write("l/in/a", "a", 0);
    two.write("r/b", "b", 0);
    let ran = two.sync(Way::Both);
    assert_eq!((ran.summary.done, ran.summary.failed), (3, 0));
    let same = vec!["b=b".to_owned(), "in/".into(), "in/a=a".into()];
    assert_eq!(two.trees(), [same.clone(), same]);
    assert_eq!(two.plan(Way::Both).changes, []);

    // Now one is deleted here and another one changed there.
    fs::remove_dir_all(two.place.path("l/in")).unwrap();
    two.write("r/b", "newer", 1);
    let plan = two.plan(Way::Both);
    assert!(!plan.is_first);
    assert_eq!(two.run(plan).summary.failed, 0);
    // There is no bin, so both old ones were kept, each on its side.
    assert_eq!(two.place.tree("l"), [format!("{KEPT}/"), format!("{KEPT}/b=b"), "b=newer".into()]);
    let kept = [format!("{KEPT}/"), format!("{KEPT}/in/"), format!("{KEPT}/in/a=a"), "b=newer".into()];
    assert_eq!(two.place.tree("r"), kept);
}

#[test]
fn deleted_and_replaced_files_are_kept_where_there_is_no_bin_and_never_synced() {
    let two = Two::new();
    two.write("l/a", "new", 1);
    two.write("r/a", "old", 0);
    two.write("r/x/a", "gone", 0);
    let ran = two.sync(Way::ToRight);
    assert_eq!((ran.summary.done, ran.summary.failed), (2, 0));
    let kept = [format!("{KEPT}/"), format!("{KEPT}/a=old"), format!("{KEPT}/x/"), format!("{KEPT}/x/a=gone")];
    assert_eq!(two.place.tree("r"), [kept.as_slice(), &["a=new".into()]].concat());
    assert_eq!(two.place.tree("l"), ["a=new"]);
    assert_eq!(two.plan(Way::Both).changes, []);
}

#[test]
fn a_file_that_changed_after_the_plan_is_left_alone() {
    let two = Two::new();
    for name in ["l/a", "l/b", "l/c"] {
        two.write(name, "new", 1);
    }
    two.write("r/b", "old", 0);
    two.write("r/gone/x", "x", 0);
    let plan = two.plan(Way::ToRight);
    two.write("l/a", "other", 2);
    two.write("r/b", "edited", 3);
    two.write("r/gone/new", "work", 0);
    let ran = two.run(plan);
    let failed: Vec<_> = ran.failures.iter().map(|failure| failure.code).collect();
    assert_eq!((failed, ran.summary.done), (vec!["changed"; 3], 1));
    assert_eq!(two.place.tree("r"), ["b=edited", "c=new", "gone/", "gone/new=work", "gone/x=x"]);
}

#[test]
fn nothing_happens_without_an_answer_when_both_sides_changed() {
    let two = Two::new();
    two.write("l/a", "one", 0);
    two.sync(Way::Both);
    two.write("l/a", "left", 1);
    two.write("r/a", "right", 2);
    let mut plan = two.plan(Way::Both);
    assert!(matches!(plan.changes[0].action, Action::Ask(_)));
    two.run(plan.clone());
    assert_eq!(two.trees(), [["a=left"], ["a=right"]]);
    choose(&mut plan.changes, 0, Some(Side::Left));
    two.run(plan);
    assert_eq!(two.place.read("r/a"), "left");
    assert_eq!(two.place.read(&format!("r/{KEPT}/a")), "right");
}

#[test]
fn an_empty_or_missing_side_stops_the_sync() {
    let two = Two::new();
    two.write("l/a", "a", 0);
    two.sync(Way::Both);
    fs::remove_file(two.place.path("r/a")).unwrap();
    assert_eq!(two.look(Way::Both), Planning::Stopped(Side::Right));
    fs::remove_dir(two.place.path("r")).unwrap();
    assert_eq!(two.look(Way::Both), Planning::Failed { side: Some(Side::Right), code: "not_found" });
    // The user says that it is right so. Then everything is new, and nothing goes.
    two.place.folder("r");
    two.sync.begin_anew(two.place.path("l"), two.place.path("r")).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(two.plan(Way::Both).changes[0].action, Action::Copy(Side::Right));
}

#[test]
fn a_plan_for_another_folder_at_the_same_place_does_nothing() {
    let two = Two::new();
    two.write("l/a", "a", 0);
    let plan = two.plan(Way::Both);
    fs::rename(two.place.path("r"), two.place.path("old")).unwrap();
    two.place.folder("r");
    let ran = two.run(plan);
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("drive_gone")));
    assert!(two.place.tree("r").is_empty());
}

#[test]
fn after_a_stop_halfway_the_next_look_finds_the_rest() {
    let two = Two::new();
    for number in 0..200 {
        two.write(&format!("l/{number}"), "text", 0);
    }
    let plan = two.plan(Way::Both);
    let task = Task::Sync { folders: plan.folders, changes: plan.changes };
    let job = two.place.operations.start(task).unwrap();
    // The first news is from the first round.
    job.next_blocking();
    job.stop();
    while job.next_blocking().is_some() {}
    let left = two.plan(Way::Both).changes;
    assert!(left.iter().all(|change| change.action == Action::Copy(Side::Right)));
    assert_eq!(left.len() + two.place.tree("r").len(), 200);
    two.sync(Way::Both);
    assert_eq!(two.place.tree("r").len(), 200);
}

#[test]
fn after_undo_nothing_is_taken_for_deleted() {
    let two = Two::new();
    two.write("l/a", "a", 0);
    two.sync(Way::Both);
    assert_eq!(two.place.run(Task::Undo(None)).summary.done, 1);
    assert!(two.place.tree("r").is_empty());
    assert_eq!(two.plan(Way::Both).changes[0].action, Action::Copy(Side::Right));
}

#[test]
fn a_folder_inside_the_other_one_and_links_are_not_synced() {
    let two = Two::new();
    let running = two.sync.plan(two.place.path("l"), two.place.folder("l/in"), Way::Both).unwrap();
    assert_eq!(running.next_blocking(), Some(Planning::Failed { side: None, code: "into_itself" }));
    two.write("r/in/b", "b", 0);
    two.sync(Way::Both);
    // A link took the place of the folder on one side. That is no reason to delete it on the other.
    fs::remove_dir_all(two.place.path("l/in")).unwrap();
    let outside = two.place.folder("outside");
    let made =
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([two.place.path("l/in"), outside]).output();
    assert!(made.unwrap().status.success());
    let plan = two.plan(Way::Both);
    assert_eq!((plan.changes, plan.left_out), (vec![], 1));
    fs::remove_dir(two.place.path("l/in")).unwrap();
}

#[test]
fn a_large_download_is_asked_about_before_a_sync() {
    let mut two = Two::new();
    two.write("l/film", "film", 0);
    two.place.operations.downloads =
        |items, _, _| Download { files: items.len() as u64, bytes: 3 << 30, is_partial: false };
    let ran = two.sync(Way::Both);
    assert!(matches!(ran.questions[..], [Question::Download(Download { files: 1, .. })]));
    assert_eq!(ran.summary.done, 0);
    assert_eq!(two.trees(), [vec!["film=film".to_owned()], Vec::new()]);
}
