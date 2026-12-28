//! Real operations on real files, only inside a fresh temporary folder.

use std::{
    fs::{self, File},
    time::SystemTime,
};

use backend_core::operations::conflicts::Answer;

use super::{test_place::*, *};

#[test]
fn copy_and_move_keep_everything_and_say_how_it_went() {
    let place = Place::new();
    let (one, tree) = (place.file("from/one.txt", "one"), place.file("from/tree/deep/two.txt", "two"));
    let tree = tree.parent().unwrap().parent().unwrap().to_path_buf();
    let to = place.folder("to");
    let ran = place.run(Task::Copy { items: vec![one.clone(), tree.clone()], to: to.clone() });
    assert_eq!(
        ran.summary,
        Summary { done: 2, placed: vec![to.join("one.txt"), to.join("tree")], ..Summary::default() }
    );
    assert_eq!(place.tree("to"), ["one.txt=one", "tree/", "tree/deep/", "tree/deep/two.txt=two"]);
    assert_eq!(place.tree("from"), place.tree("to"));

    let moved = place.folder("moved");
    let ran = place.run(Task::Move { items: vec![one, tree], to: moved });
    assert_eq!(ran.summary.done, 2);
    assert_eq!(place.tree("moved"), place.tree("to"));
    assert!(place.tree("from").is_empty());
}

#[test]
fn a_folder_never_goes_into_itself() {
    let place = Place::new();
    place.file("a/inside/x.txt", "x");
    let before = place.tree("a");
    for task in [
        Task::Copy { items: vec![place.path("a")], to: place.path("A/inside") },
        Task::Move { items: vec![place.path("a")], to: place.path("a") },
    ] {
        let ran = place.run(task);
        assert_eq!((ran.summary.problem, ran.summary.done), (Some("into_itself"), 0));
    }
    assert_eq!(place.tree("a"), before);
    assert!(place.history().entries.is_empty());
}

#[test]
fn copying_into_the_same_folder_makes_a_second_one_and_moving_does_nothing() {
    let place = Place::new();
    let file = place.file("a/x.txt", "x");
    let copied = place.run(Task::Copy { items: vec![file.clone()], to: place.path("a") });
    assert_eq!(copied.summary.done, 1);
    assert_eq!(place.tree("a"), ["x (2).txt=x", "x.txt=x"]);
    let moved = place.run(Task::Move { items: vec![file], to: place.path("a") });
    assert_eq!((moved.summary.done, moved.summary.skipped), (0, 1));
    assert_eq!(place.tree("a").len(), 2);
}

/// Three files with a taken name, one of them identical, and one free.
fn conflicts(place: &Place, moving: bool) -> Task {
    let items: Vec<_> = ["old", "new", "same", "free"]
        .iter()
        .map(|name| place.file(&format!("from/{name}.txt"), &format!("in {name}")))
        .collect();
    place.file("to/old.txt", "there, newer");
    place.file("to/new.txt", "there, older");
    place.file("to/same.txt", "in same");
    let day = Duration::from_secs(86_400);
    let date =
        |name: &str, date| File::options().write(true).open(place.path(name)).unwrap().set_modified(date).unwrap();
    date("from/old.txt", SystemTime::now() - 3 * day);
    date("to/new.txt", SystemTime::now() - 3 * day);
    let to = place.path("to");
    if moving { Task::Move { items, to } } else { Task::Copy { items, to } }
}

#[test]
fn every_answer_does_what_it_says_and_nothing_is_replaced_without_one() {
    for (answer, expected) in [
        (Answer::Replace, vec!["free.txt=in free", "new.txt=in new", "old.txt=in old", "same.txt=in same"]),
        (Answer::NewerOnly, vec!["free.txt=in free", "new.txt=in new", "old.txt=there, newer", "same.txt=in same"]),
        (Answer::Skip, vec!["free.txt=in free", "new.txt=there, older", "old.txt=there, newer", "same.txt=in same"]),
        (
            Answer::KeepBoth,
            vec![
                "free.txt=in free",
                "new (2).txt=in new",
                "new.txt=there, older",
                "old (2).txt=in old",
                "old.txt=there, newer",
                "same.txt=in same",
            ],
        ),
    ] {
        for moving in [false, true] {
            let place = Place::new();
            let task = conflicts(&place, moving);
            let ran = place.run_with(task, all(answer));
            assert_eq!(place.tree("to"), expected, "{answer:?} moving {moving}");
            assert_eq!((ran.questions.len(), ran.summary.identical, ran.summary.failed), (1, 1, 0));
            assert!(matches!(ran.questions[0], Question::Conflict { waiting: 2, for_good: true, .. }));
            // What was skipped stays where it was.
            let left = 1 + ran.summary.skipped;
            assert_eq!(place.tree("from").len(), if moving { left } else { 4 });
        }
    }
}

#[test]
fn other_files_are_copied_while_the_question_waits_and_leaving_replaces_nothing() {
    let place = Place::new();
    let job = place.operations.start(conflicts(&place, false)).unwrap();
    while !matches!(job.next_blocking(), Some(Event::Ask(_))) {}
    while place.read("to/free.txt") != "in free" {
        std::thread::sleep(Duration::from_millis(5));
    }
    // Other work goes on too.
    let made = place.run(Task::New { inside: place.path("to"), name: "New".into(), kind: ItemKind::Folder });
    assert_eq!(made.summary.made, Some(place.path("to/New")));
    drop(job);
    // The next job can only begin once the dropped one is over.
    place.run(Task::New { inside: place.path("to"), name: "New".into(), kind: ItemKind::Folder });
    assert_eq!(place.read("to/old.txt"), "there, newer");
    assert_eq!(place.read("to/new.txt"), "there, older");
    assert_eq!(place.tree("to").len(), 6);
}

#[test]
fn a_file_that_changed_while_the_question_waited_is_asked_about_again() {
    let place = Place::new();
    let (from, to) = (place.file("from/a.txt", "incoming"), place.file("to/a.txt", "old"));
    let ran = place.run_with(Task::Copy { items: vec![from], to: place.path("to") }, |question| {
        let Question::Conflict { conflict, .. } = question else { panic!() };
        if conflict.existing.size == 3 {
            fs::write(&to, "newer work").unwrap();
            return Reply::Conflict { answer: Answer::Replace, same_for_the_rest: false };
        }
        Reply::Conflict { answer: Answer::Skip, same_for_the_rest: false }
    });
    assert_eq!(ran.questions.len(), 2);
    assert_eq!(place.read("to/a.txt"), "newer work");
}

#[test]
fn folders_with_one_name_are_merged_and_a_moved_one_leaves_nothing_behind() {
    for moving in [false, true] {
        let place = Place::new();
        place.file("from/tree/a.txt", "a");
        place.file("from/tree/deep/b.txt", "new b");
        place.file("from/tree/only here/c.txt", "c");
        place.file("to/tree/deep/b.txt", "b");
        place.file("to/tree/deep/kept.txt", "kept");
        let (items, to) = (vec![place.path("from/tree")], place.path("to"));
        let task = if moving { Task::Move { items, to } } else { Task::Copy { items, to } };
        let ran = place.run_with(task, all(Answer::Replace));
        assert_eq!((ran.questions.len(), ran.summary.done), (1, 3));
        let expected =
            ["a.txt=a", "deep/", "deep/b.txt=new b", "deep/kept.txt=kept", "only here/", "only here/c.txt=c"];
        assert_eq!(place.tree("to/tree"), expected);
        assert_eq!(place.path("from/tree").exists(), !moving);
    }
}

#[test]
fn an_empty_folder_the_user_skipped_stays() {
    let place = Place::new();
    place.folder("from/tree/x");
    place.file("to/tree/x", "a file");
    let task = Task::Move { items: vec![place.path("from/tree")], to: place.path("to") };
    let ran = place.run_with(task, all(Answer::Skip));
    assert_eq!((ran.questions.len(), ran.summary.skipped), (1, 1));
    assert!(place.path("from/tree/x").is_dir());
}

#[test]
fn two_items_with_one_name_do_not_overwrite_each_other() {
    let place = Place::new();
    let items = vec![place.file("a/x.txt", "first"), place.file("b/x.txt", "the second")];
    let ran = place.run_with(Task::Copy { items, to: place.folder("to") }, all(Answer::KeepBoth));
    assert_eq!(ran.questions.len(), 1);
    assert_eq!(place.tree("to"), ["x (2).txt=the second", "x.txt=first"]);
}

#[test]
fn new_items_get_a_free_name() {
    let place = Place::new();
    let make =
        |name: &str, kind| place.run(Task::New { inside: place.root.clone(), name: name.into(), kind }).summary.made;
    assert_eq!(make("New.txt", ItemKind::File), Some(place.path("New.txt")));
    assert_eq!(make("New.txt", ItemKind::File), Some(place.path("New (2).txt")));
    assert_eq!(make("New", ItemKind::Folder), Some(place.path("New")));
}

#[test]
fn rename_explains_bad_names_and_asks_when_the_name_is_taken() {
    let place = Place::new();
    let item = place.file("photo.txt", "photo");
    place.file("taken.txt", "taken");
    let rename = |name: &str| Task::Rename { item: item.clone(), name: name.into() };
    assert_eq!(place.run(rename("a?")).summary.problem, Some("forbidden_character"));
    assert_eq!(place.run(rename("photo.txt")).summary.done, 0);
    let ran = place.run_with(rename("taken.txt"), all(Answer::Skip));
    assert_eq!((ran.questions.len(), ran.summary.skipped), (1, 1));
    assert_eq!(place.read("taken.txt"), "taken");
    assert_eq!(place.run(rename("PHOTO.txt")).summary.done, 1);
    let ran = place.run_with(rename("taken.txt"), all(Answer::KeepBoth));
    assert_eq!((ran.summary.done, ran.summary.made), (1, Some(place.path("taken (2).txt"))));
    assert_eq!((place.read("taken.txt"), place.read("taken (2).txt")), ("taken".into(), "photo".into()));

    // Two folders are never joined by a rename.
    let folder = place.folder("one");
    place.folder("two");
    let ran = place.run(Task::Rename { item: folder, name: "two".into() });
    assert_eq!(ran.failures[0].code, "name_taken");
}

#[test]
fn a_new_folder_can_be_several_and_uses_those_that_are_there() {
    let place = Place::new();
    let nest = |names: &[&str]| {
        let folder = place.folder("in/New folder");
        place.run(Task::Nest { folder, names: names.iter().map(|name| name.to_string()).collect() })
    };
    assert_eq!(nest(&["a", "b", "c"]).summary.done, 1);
    assert_eq!(place.tree("in"), ["a/", "a/b/", "a/b/c/"]);
    assert_eq!(nest(&["A", "b", "d", "e"]).summary.done, 1);
    assert_eq!(place.tree("in"), ["a/", "a/b/", "a/b/c/", "a/b/d/", "a/b/d/e/"]);
    // The name it has already is one of them.
    assert_eq!(nest(&["New folder", "x"]).summary.done, 1);
    assert_eq!(place.tree("in/New folder"), ["x/"]);
    // Nothing is made when all are there, a file is in the way, or a name leads out.
    place.file("in/file", "f");
    let before = place.tree("in");
    for (names, reason) in
        [(["a", "b"], "name_taken"), (["file", "b"], "name_taken"), (["..", "b"], "ends_with_dot_or_space")]
    {
        assert_eq!(nest(&names).summary.problem, Some(reason));
        assert_eq!(place.tree("in"), before);
    }
}

#[test]
fn a_permanent_delete_asks_with_count_and_size_and_no_means_no() {
    let place = Place::new();
    place.file("tree/a.txt", "12345");
    place.file("tree/deep/b.txt", "123");
    let task = Task::Delete { items: vec![place.path("tree"), place.path("tree/a.txt")], forever: false, ask: false };
    let ran = place.run_with(task.clone(), |_| Reply::No);
    let Question::Delete(asked) = &ran.questions[0] else { panic!() };
    assert_eq!((asked.chosen, asked.count, asked.bytes, asked.counted_all), (1, 4, 8, true));
    assert!(asked.permanent && asked.no_bin && asked.dangers.is_empty());
    assert_eq!(place.tree("tree").len(), 3);
    assert_eq!(place.run_with(task, |_| Reply::Yes).summary.done, 1);
    assert!(!place.path("tree").exists());
    let entry = &place.history().entries[0];
    assert!(!entry.can_undo && !entry.can_redo);
}

#[test]
fn deleting_what_the_pc_needs_is_asked_as_a_danger() {
    let place = Place::new();
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let programs = PathBuf::from(std::env::var_os("ProgramFiles").unwrap());
    let places = look::protected_places();
    let dangers = |item: &Path| {
        let items = [look::real(item)];
        let request =
            backend_core::operations::danger::DeleteRequest { items: &items, count: 1, has_bin: true, skip_bin: false };
        backend_core::operations::danger::check_delete(request, &places).dangers
    };
    // Only the check runs here. Nothing outside the temporary folder is ever given to a task.
    assert_eq!(dangers(&home), [Danger::UserFolder]);
    assert_eq!(dangers(&system.join("System32")), [Danger::SystemFolder]);
    assert_eq!(dangers(&programs), [Danger::ProgramFolder]);
    assert!(dangers(system.parent().unwrap()).contains(&Danger::WholeDrive));

    for number in 0..1_001 {
        place.file(&format!("many/{number}"), "");
    }
    let ran =
        place.run_with(Task::Delete { items: vec![place.path("many")], forever: true, ask: false }, |_| Reply::No);
    assert!(matches!(&ran.questions[0], Question::Delete(asked) if asked.dangers == [Danger::ManyItems]));
}

#[test]
fn a_large_download_is_asked_about_before_anything_happens() {
    let mut place = Place::new();
    let file = place.file("from/film.mkv", "film");
    let to = place.folder("to");
    let copy = Task::Copy { items: vec![file.clone()], to: to.clone() };
    place.operations.downloads = |_, to, _| {
        // Only a move has a place to compare with.
        Download { files: 1, bytes: if to.is_some() { 0 } else { 3 << 30 }, is_partial: false }
    };
    let ran = place.run_with(copy.clone(), |_| Reply::No);
    assert!(matches!(ran.questions[..], [Question::Download(Download { files: 1, .. })]));
    assert_eq!((ran.summary.done, ran.summary.failed), (0, 0));
    assert!(!to.join("film.mkv").exists() && place.history().entries.is_empty());
    assert_eq!(place.run_with(copy, |_| Reply::Yes).summary.done, 1);
    let ran = place.run(Task::Move { items: vec![file], to: place.folder("other") });
    assert_eq!((ran.questions.len(), ran.summary.done), (0, 1));
}

#[test]
fn a_copy_tells_what_is_new_in_the_folder() {
    let place = Place::new();
    let items = vec![place.file("from/a.txt", "a"), place.file("from/Photos/1.jpg", "1").parent().unwrap().into()];
    place.file("to/a.txt", "other");
    place.file("to/Photos/2.jpg", "2");
    let ran = place.run_with(Task::Copy { items, to: place.path("to") }, all(Answer::KeepBoth));
    // Of a folder that was there already, the user sees the folder.
    assert_eq!(ran.summary.placed, [place.path("to/Photos"), place.path("to/a (2).txt")]);
}

#[test]
fn a_careful_move_to_another_drive_can_be_undone() {
    let place = Place::new();
    let file = place.file("from/tree/a.txt", "a");
    // The build folder is on another drive on some PCs. On the others there is nothing to test here.
    let far = std::env::current_exe().unwrap().with_file_name(format!("far-{}", std::process::id()));
    fs::create_dir(&far).unwrap();
    let care = Care { verify: true, exact: true, quiet: true };
    let run = |task: Task| {
        let job = place.operations.start_with(task, care).unwrap();
        let mut summary = None;
        while let Some(event) = job.next_blocking() {
            assert!(!matches!(event, Event::Ask(_) | Event::Failed(_)), "{event:?}");
            if let Event::Finished(end) = event {
                summary = Some(end);
            }
        }
        summary.unwrap()
    };
    let moved = run(Task::Move { items: vec![file.parent().unwrap().into()], to: far.clone() });
    let there = fs::read_to_string(far.join("tree/a.txt"));
    let left = place.tree("from");
    let undone = run(Task::Undo(None));
    let emptied = fs::read_dir(&far).unwrap().count();
    fs::remove_dir_all(&far).unwrap();
    assert_eq!((moved.done, moved.failed, there.unwrap(), left), (1, 0, "a".into(), Vec::new()));
    assert_eq!((undone.done, undone.failed, emptied), (1, 0, 0));
    assert_eq!(place.tree("from"), ["tree/", "tree/a.txt=a"]);
}

#[test]
fn a_new_file_from_a_template_can_be_undone() {
    use backend_system::shell::{Template, TemplateContent};
    let place = Place::new();
    let own = place.file("mine/Letter.txt", "Dear");
    let contents = [
        (TemplateContent::Nothing, "New.txt", ""),
        (TemplateContent::CopyOf(own), "New (2).txt", "Dear"),
        (TemplateContent::Bytes(b"PK".into()), "New (3).txt", "PK"),
    ];
    place.folder("to");
    for (content, name, text) in contents {
        let template = Template { name: "Text".into(), ending: ".txt".into(), content, is_own: false };
        let ran = place.run(Task::NewFrom { inside: place.path("to"), name: "New".into(), template });
        assert_eq!(ran.summary.made, Some(place.path("to").join(name)));
        assert_eq!(place.read(&format!("to/{name}")), text);
    }
    for _ in 0..3 {
        assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    }
    assert!(place.tree("to").is_empty());
}
