//! Runs real steps in a temp folder, with a plain folder as the "bin".

use super::{
    edits::{Edit, Field},
    journal::*,
    undo::{Facts, UndoProblem, check, was_done},
    *,
};
use crate::store::{
    Store,
    tests::{TempFolder, helper_folder, run_and_kill},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

struct Desk {
    /// First, so the database is closed before its folder is removed.
    store: Store,
    folder: TempFolder,
}

impl Desk {
    fn new() -> Self {
        let folder = TempFolder::new();
        fs::create_dir(folder.0.join("bin")).unwrap();
        let store = Store::open(&folder.0.join("data.db")).unwrap().0;
        Self { folder, store }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.0.join(name)
    }

    fn restart(&mut self) {
        self.store = Store::in_memory().unwrap();
        self.store = Store::open(&self.path("data.db")).unwrap().0;
    }

    /// Does one step. Returns the new place in the bin for a recycled item.
    fn carry_out(&self, step: &Step) -> Option<PathBuf> {
        match step {
            Step::Copy { from, to, .. } => drop(fs::copy(from, to).unwrap()),
            Step::Move { from, to, .. }
            | Step::Rename { from, to }
            | Step::Unpack { from, to }
            | Step::Restore { bin: from, to } => fs::rename(from, to).unwrap(),
            Step::Link { from, to, .. } => fs::hard_link(from, to).unwrap(),
            Step::New { path, kind: ItemKind::Folder } => fs::create_dir(path).unwrap(),
            Step::New { path, .. } => fs::write(path, "").unwrap(),
            Step::Recycle { path } => {
                static NEXT: AtomicU32 = AtomicU32::new(0);
                let place = self.path("bin").join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
                fs::rename(path, &place).unwrap();
                return Some(place);
            }
            Step::Delete { path } => fs::remove_file(path).unwrap(),
            Step::Edit { path, edits } => {
                let changed = |edit: &Edit| assert_ne!(edit.before, edit.after, "{}", path.display());
                edits.iter().for_each(changed);
            }
        }
        None
    }

    fn finish(&self, ids: &[StepId], steps: &[Step]) {
        for (id, step) in ids.iter().zip(steps) {
            let bin = self.carry_out(step);
            mark_done(&self.store, *id, step.target().and_then(look), bin.as_deref()).unwrap();
        }
    }

    fn run(&self, kind: OperationKind, steps: &[Step]) -> OperationId {
        let operation = begin(&self.store, kind).unwrap();
        self.finish(&plan(&self.store, operation, steps).unwrap(), steps);
        operation
    }

    fn reverse(&self, operation: OperationId, direction: Direction) -> usize {
        let plan = match direction {
            Direction::Undo => undo_plan(&self.store, operation),
            Direction::Redo => redo_plan(&self.store, operation),
        }
        .unwrap();
        for step in &plan.steps {
            let id = plan_reverse(&self.store, operation, direction, std::slice::from_ref(step)).unwrap();
            assert_eq!(check(step, &facts(&step.step)), None);
            self.finish(&id, std::slice::from_ref(&step.step));
        }
        plan.steps.len()
    }

    /// Names and contents in the work folder.
    fn state(&self) -> Vec<(PathBuf, String)> {
        let mut all: Vec<_> = fs::read_dir(self.path("work"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| (path.clone(), fs::read_to_string(&path).unwrap_or("folder".into())))
            .collect();
        all.sort();
        all
    }

    fn entry(&self) -> HistoryEntry {
        history(&self.store, 1).unwrap().remove(0)
    }
}

fn look(path: &Path) -> Option<Stamp> {
    let data = fs::metadata(path).ok()?;
    if data.is_dir() {
        let inside: Vec<_> = fs::read_dir(path).ok()?.filter_map(|entry| look(&entry.ok()?.path())).collect();
        let size = inside.iter().map(|one| one.size).sum();
        return Some(Stamp {
            kind: ItemKind::Folder,
            size,
            modified: inside.iter().filter_map(|one| one.modified).max(),
        });
    }
    Some(Stamp { kind: ItemKind::File, size: data.len(), modified: data.modified().ok() })
}

fn facts(step: &Step) -> Facts {
    Facts {
        source: step.source().and_then(look),
        target: step.target().and_then(look),
        target_folder: step.target().and_then(Path::parent).is_some_and(Path::exists),
    }
}

fn one_of_each(work: &Path) -> Vec<Step> {
    let path = |name: &str| work.join(name);
    vec![
        Step::New { path: path("new"), kind: ItemKind::Folder },
        Step::New { path: path("new.txt"), kind: ItemKind::File },
        Step::Copy { from: path("a.txt"), to: path("a (2).txt"), replace: false },
        Step::Rename { from: path("a.txt"), to: path("A.txt") },
        Step::Recycle { path: path("b.txt") },
        Step::Move { from: path("A.txt"), to: path("new/b.txt"), replace: false },
        Step::Unpack { from: work.with_file_name("unpacked.txt"), to: path("unpacked.txt") },
    ]
}

/// A desk with work/a.txt, work/b.txt and one step of every kind that can be undone.
fn every_kind() -> (Desk, Vec<Step>) {
    let desk = Desk::new();
    fs::create_dir(desk.path("work")).unwrap();
    fs::write(desk.path("work/a.txt"), "a").unwrap();
    fs::write(desk.path("work/b.txt"), "b").unwrap();
    fs::write(desk.path("unpacked.txt"), "unpacked").unwrap();
    let steps = one_of_each(&desk.path("work"));
    (desk, steps)
}

#[test]
fn every_kind_is_undone_and_redone_after_restarts() {
    let (mut desk, steps) = every_kind();
    let before = desk.state();
    let operation = desk.run(OperationKind::Move, &steps);
    let after = desk.state();
    assert_ne!(before, after);
    for _ in 0..3 {
        desk.restart();
        assert_eq!((desk.entry().can_undo, desk.entry().can_redo), (true, false));
        assert_eq!(desk.reverse(operation, Direction::Undo), steps.len());
        assert_eq!(desk.state(), before);
        desk.restart();
        assert_eq!((desk.entry().can_undo, desk.entry().can_redo), (false, true));
        assert_eq!(desk.reverse(operation, Direction::Redo), steps.len());
        assert_eq!(desk.state(), after);
    }
    let entry = desk.entry();
    assert_eq!((entry.id, entry.kind, entry.steps), (operation, OperationKind::Move, 7));
    assert_eq!(entry.example, desk.path("work").join("new"));
    assert!(entry.started.elapsed().unwrap() < Duration::from_secs(60));
}

#[test]
fn a_replaced_file_comes_back() {
    let (desk, _) = every_kind();
    let before = desk.state();
    let conflict = conflicts::Conflict {
        from: desk.path("work/a.txt"),
        to: desk.path("work/b.txt"),
        incoming: look(&desk.path("work/a.txt")).unwrap(),
        existing: look(&desk.path("work/b.txt")).unwrap(),
    };
    let free = desk.path("work/b (2).txt");
    let steps = conflicts::Conflicts::new(false).steps(&conflict, conflicts::Decision::Replace, &free, true);
    let operation = desk.run(OperationKind::Copy, &steps);
    assert_eq!(fs::read_to_string(desk.path("work/b.txt")).unwrap(), "a");
    desk.reverse(operation, Direction::Undo);
    assert_eq!(desk.state(), before);
}

#[test]
fn an_undo_that_stopped_halfway_can_go_on() {
    let (desk, steps) = every_kind();
    let before = desk.state();
    let operation = desk.run(OperationKind::Move, &steps);
    let part = undo_plan(&desk.store, operation).unwrap().steps[..2].to_vec();
    let ids = plan_reverse(&desk.store, operation, Direction::Undo, &part).unwrap();
    desk.finish(&ids[..1], std::slice::from_ref(&part[0].step));
    mark_not_done(&desk.store, &ids[1..]).unwrap();
    assert_eq!((desk.entry().can_undo, desk.entry().can_redo, desk.entry().steps), (true, true, 7));
    assert_eq!(desk.reverse(operation, Direction::Undo), 6);
    assert_eq!(desk.state(), before);
    assert_eq!(desk.reverse(operation, Direction::Redo), 7);
}

#[test]
fn steps_for_good_say_so_and_stay() {
    let (desk, _) = every_kind();
    let (a, b) = (desk.path("work/a.txt"), desk.path("work/b.txt"));
    let steps = [
        Step::Copy { from: a.clone(), to: b.clone(), replace: true },
        Step::Move { from: a.clone(), to: b.clone(), replace: true },
        Step::Delete { path: b },
    ];
    assert!(steps.iter().all(|step| !step.can_undo()));
    let operation = desk.run(OperationKind::Delete, &steps);
    let plan = undo_plan(&desk.store, operation).unwrap();
    assert_eq!((plan.steps.len(), plan.cannot), (0, 3));
    assert!(!desk.entry().can_undo);
    // A recycled item whose place in the bin is unknown cannot be found again.
    fs::write(&a, "").unwrap();
    let operation = begin(&desk.store, OperationKind::Delete).unwrap();
    let ids = journal::plan(&desk.store, operation, &[Step::Recycle { path: a }]).unwrap();
    mark_done(&desk.store, ids[0], None, None).unwrap();
    assert_eq!(undo_plan(&desk.store, operation).unwrap().cannot, 1);
    assert!(!desk.entry().can_undo);
}

#[test]
fn undo_asks_before_losing_newer_work() {
    let (desk, steps) = every_kind();
    let operation = desk.run(OperationKind::Move, &steps);
    let plan = undo_plan(&desk.store, operation).unwrap().steps;
    let find = |step: Step| plan.iter().find(|one| one.step == step).unwrap();
    let copy = find(Step::Recycle { path: desk.path("work").join("a (2).txt") });
    assert_eq!(check(copy, &facts(&copy.step)), None);
    fs::write(desk.path("work").join("a (2).txt"), "newer work").unwrap();
    assert_eq!(check(copy, &facts(&copy.step)), Some(UndoProblem::Changed));
    fs::remove_file(desk.path("work").join("a (2).txt")).unwrap();
    assert_eq!(check(copy, &facts(&copy.step)), Some(UndoProblem::Missing));

    let restore = plan.iter().find(|one| matches!(one.step, Step::Restore { .. })).unwrap();
    fs::write(desk.path("work").join("b.txt"), "someone else's").unwrap();
    assert_eq!(check(restore, &facts(&restore.step)), Some(UndoProblem::NameTaken));
    fs::rename(desk.path("work"), desk.path("elsewhere")).unwrap();
    assert_eq!(check(restore, &facts(&restore.step)), Some(UndoProblem::FolderMissing));
}

#[test]
fn failed_and_running_steps_are_not_undone() {
    let (desk, steps) = every_kind();
    let operation = begin(&desk.store, OperationKind::New).unwrap();
    let ids = plan(&desk.store, operation, &steps[..2]).unwrap();
    assert_eq!(history(&desk.store, 10).unwrap(), [], "nothing is done yet");
    desk.finish(&ids[..1], &steps[..1]);
    assert_eq!(undo_plan(&desk.store, operation), Err(OperationError::NotSettled));
    assert!(!desk.entry().can_undo);
    mark_not_done(&desk.store, &ids).unwrap();
    assert_eq!(undo_plan(&desk.store, operation).unwrap().steps.len(), 1, "a finished step stays");
    let (newer, limit) = (desk.run(OperationKind::New, &steps[1..2]), 1);
    assert_eq!(history(&desk.store, limit).unwrap().iter().map(|one| one.id).collect::<Vec<_>>(), [newer]);
    assert_eq!(history(&desk.store, 10).unwrap().len(), 2);
}

#[test]
fn a_kill_between_the_two_writes_is_settled_at_the_next_start() {
    let (desk, steps) = every_kind();
    let folder = &desk.folder.0;
    let before = desk.state();
    run_and_kill("operations::journal_tests::helper_stops_between_the_writes", folder, Duration::ZERO);
    assert_ne!(desk.state(), before);
    let left = cut_off(&desk.store).unwrap();
    assert_eq!(left.iter().map(|one| one.step.clone()).collect::<Vec<_>>(), steps[3..]);
    for (number, one) in left.iter().enumerate() {
        let done = was_done(&one.step, &facts(&one.step));
        assert_eq!(done, number == 0, "only the first of these had been done");
        if done {
            mark_done(&desk.store, one.id, None, None).unwrap();
        } else {
            mark_not_done(&desk.store, &[one.id]).unwrap();
        }
    }
    let operation = desk.entry().id;
    assert_eq!(desk.reverse(operation, Direction::Undo), 4);
    assert_eq!(desk.state(), before);
}

#[test]
#[ignore = "started by the test above"]
fn helper_stops_between_the_writes() {
    let Some(folder) = helper_folder() else { return };
    let store = Store::open(&folder.join("data.db")).unwrap().0;
    let steps = one_of_each(&folder.join("work"));
    // The owner of this folder is the parent process, so it must stay when this one ends.
    let desk =
        std::mem::ManuallyDrop::new(Desk { folder: TempFolder(crate::free_folder::FreeFolder(folder.clone())), store });
    let operation = begin(&desk.store, OperationKind::Move).unwrap();
    let ids = plan(&desk.store, operation, &steps).unwrap();
    desk.finish(&ids[..3], &steps[..3]);
    desk.carry_out(&steps[3]);
    fs::write(folder.join("ready"), "").unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn links_come_back_from_the_database_as_they_were() {
    let mut desk = Desk::new();
    fs::write(desk.path("a"), "a").unwrap();
    let steps =
        LinkKind::ALL.map(|kind| Step::Link { from: desk.path("a"), to: desk.path(&format!("{kind:?}")), kind });
    let operation = desk.run(OperationKind::Link, &steps);
    desk.restart();
    assert_eq!(history(&desk.store, 9).unwrap()[0].kind, OperationKind::Link);
    let plan = undo_plan(&desk.store, operation).unwrap();
    assert_eq!(plan.steps.len(), 4);
    assert!(plan.steps.iter().all(|step| matches!(step.step, Step::Recycle { .. })));
    assert_eq!(desk.reverse(operation, Direction::Undo), 4);
    assert!(desk.path("a").exists() && !desk.path("Hard").exists());
}

#[test]
fn a_long_history_is_shortened_but_keeps_what_was_cut_off() {
    let desk = Desk::new();
    let make = |name: String| [Step::New { path: desk.path(&name), kind: ItemKind::File }];
    // Cut off: planned, and nobody knows how it ended.
    let cut = begin(&desk.store, OperationKind::New).unwrap();
    plan(&desk.store, cut, &make("cut".into())).unwrap();
    let ids: Vec<_> = (0..6).map(|number| desk.run(OperationKind::New, &make(number.to_string()))).collect();
    assert_eq!(shorten(&desk.store, 2).unwrap(), 4);
    let left: Vec<_> = history(&desk.store, 99).unwrap().iter().map(|entry| entry.id).collect();
    assert!(left.starts_with(&[ids[5], ids[4]]) && left.len() <= 3, "{left:?}");
    assert_eq!(cut_off(&desk.store).unwrap().len(), 1);
    assert_eq!(shorten(&desk.store, 2).unwrap(), 0);
    // The newest can still be undone, and clearing touches no file.
    assert_eq!(desk.reverse(ids[5], Direction::Undo), 1);
    assert_eq!(shorten(&desk.store, 0).unwrap(), 2);
    assert!(desk.path("4").exists());
}

#[test]
fn work_on_archives_is_named_after_what_the_user_knows() {
    let store = Store::in_memory().unwrap();
    let path = |name: &str| PathBuf::from(r"C:\x").join(name);
    let unpack = |to: &str| Step::Unpack { from: path(r"~own\a.zip"), to: path(to) };
    let example = |kind, steps: &[Step]| {
        let ids = plan(&store, begin(&store, kind).unwrap(), steps).unwrap();
        ids.iter().for_each(|id| mark_done(&store, *id, None, None).unwrap());
        history(&store, 1).unwrap().remove(0).example
    };
    assert_eq!(example(OperationKind::Extract, &[unpack("one.txt")]), path("one.txt"));
    let steps = [
        unpack("a (2).zip"),
        Step::Recycle { path: path("a.zip") },
        Step::Rename { from: path("a (2).zip"), to: path("a.zip") },
    ];
    assert_eq!(example(OperationKind::ChangeArchive, &steps), path("a.zip"));
    let over = Step::Move { from: path(r"~own\a.zip"), to: path("a.zip"), replace: true };
    assert_eq!(example(OperationKind::ChangeArchive, &[over]), path("a.zip"));
}

#[test]
fn changed_values_go_back_and_forth() {
    let desk = Desk::new();
    let path = desk.path("song.mp3");
    fs::write(&path, "x").unwrap();
    let edit = |field, before: Option<&str>, after: Option<&str>| Edit {
        field,
        before: before.map(str::to_owned),
        after: after.map(str::to_owned),
    };
    let title = Field::Detail("System.Title".into());
    let edits = vec![edit(title.clone(), Some("Old \"ü\""), Some("new")), edit(Field::Hidden, None, Some("1"))];
    let operation = desk.run(OperationKind::Edit, &[Step::Edit { path: path.clone(), edits: edits.clone() }]);
    let back = vec![edit(Field::Hidden, Some("1"), None), edit(title, Some("new"), Some("Old \"ü\""))];
    let undo = undo_plan(&desk.store, operation).unwrap();
    assert_eq!(undo.steps[0].step, Step::Edit { path: path.clone(), edits: back });
    assert_eq!(desk.reverse(operation, Direction::Undo), 1);
    let redo = redo_plan(&desk.store, operation).unwrap();
    assert_eq!(redo.steps[0].step, Step::Edit { path, edits });
    assert_eq!(history(&desk.store, 1).unwrap()[0].kind, OperationKind::Edit);
}

#[test]
fn values_are_the_same_when_they_mean_the_same() {
    let tags = Field::Detail("System.Keywords".into());
    assert!(tags.is_same(Some("a; b"), Some(" a;b ;")));
    assert!(tags.is_same(None, Some(" ")));
    assert!(!tags.is_same(Some("a"), Some("A")));
    assert!(Field::ShortcutTarget.is_same(Some("C:\\A.exe"), Some("c:\\a.exe")));
    assert!(!Field::ShortcutArguments.is_same(Some("a"), Some("A")));
    assert!(Field::Hidden.is_same(Some("1"), Some("yes")) && !Field::Hidden.is_same(None, Some("")));
}
