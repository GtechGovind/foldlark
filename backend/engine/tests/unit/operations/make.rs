use std::fs;

use super::{
    super::{Event, Failure, Task, retry, test_place::Place},
    *,
};

const UNDO: Task = Task::Undo(None);
const REDO: Task = Task::Redo(None);

#[test]
fn chosen_items_go_into_a_new_folder_and_one_undo_brings_them_back() {
    let place = Place::with_bin();
    let items = vec![place.file("all/a.txt", "a"), place.file("all/inner/b.txt", "b").parent().unwrap().into()];
    place.file("all/c.txt", "c");
    place.folder("all/New folder");
    let before = place.tree("all");
    let ran = place.run(Task::Gather { items, name: "New folder".into() });
    assert_eq!((ran.summary.done, ran.summary.failed), (2, 0));
    assert_eq!(ran.summary.made, Some(place.path("all/New folder (2)")));
    let after = place.tree("all");
    assert!(after.contains(&"New folder (2)/a.txt=a".into()) && after.contains(&"New folder (2)/inner/b.txt=b".into()));
    assert!(after.contains(&"c.txt=c".into()) && !after.contains(&"a.txt=a".into()));
    let history = place.history().entries;
    assert_eq!((history.len(), history[0].kind), (1, OperationKind::Gather));

    assert_eq!(place.run(UNDO).summary.failed, 0);
    assert_eq!(place.tree("all"), before);
    assert_eq!(place.run(REDO).summary.failed, 0);
    assert_eq!(place.tree("all"), after);
    // Something new in the folder is not lost with it.
    place.file("all/New folder (2)/new.txt", "new");
    place.run_with(UNDO, |_| crate::operations::Reply::No);
    assert_eq!(place.read("all/New folder (2)/new.txt"), "new");
    assert_eq!(place.read("all/a.txt"), "a");
}

#[test]
fn a_busy_item_stays_and_can_follow_later() {
    let place = Place::new();
    let items = vec![place.file("a.txt", "a"), place.file("b.txt", "b")];
    use std::os::windows::fs::OpenOptionsExt;
    let busy = fs::File::options().read(true).share_mode(0).open(&items[1]).unwrap();
    let task = Task::Gather { items, name: "Both".into() };
    let ran = place.run(task.clone());
    let failed = Failure { path: place.path("b.txt"), to: Some(place.path("Both/b.txt")), code: "in_use" };
    assert_eq!((ran.summary.done, &ran.failures), (1, &vec![failed]));
    drop(busy);
    assert_eq!(place.run(retry(&task, &ran.failures).unwrap()).summary.done, 1);
    assert_eq!(place.tree("Both"), ["a.txt=a", "b.txt=b"]);
}

#[test]
fn undoing_a_link_never_touches_what_it_leads_to() {
    for (item, kind, name) in [
        ("from/tree", LinkKind::Junction, "tree"),
        ("from/a.txt", LinkKind::Hard, "a.txt"),
        ("from/a.txt", LinkKind::Shortcut, "a.txt.lnk"),
    ] {
        let place = Place::with_bin();
        place.file("from/tree/b.txt", "b");
        place.file("from/a.txt", "a");
        let (item, to) = (place.path(item), place.folder("to"));
        let ran = place.run(Task::Link { items: vec![item.clone()], to: to.clone(), kind });
        assert_eq!((ran.summary.done, &ran.summary.placed), (1, &vec![to.join(name)]), "{kind:?}");
        // The same once more gets a number, also in the same folder as the item.
        let beside = place.run(Task::Link { items: vec![item.clone(), item.clone()], to: to.clone(), kind });
        assert_eq!(beside.summary.done, 2);
        assert_eq!(fs::read_dir(&to).unwrap().count(), 3);
        for left in [1, 0] {
            assert_eq!(place.run(UNDO).summary.failed, 0, "{kind:?}");
            assert_eq!(fs::read_dir(&to).unwrap().count(), left);
        }
        assert_eq!(place.run(REDO).summary.failed, 0);
        assert!(to.join(name).exists());
        assert_eq!(place.run(UNDO).summary.failed, 0);
        assert_eq!(place.tree("from"), ["a.txt=a", "tree/", "tree/b.txt=b"]);
    }
}

#[test]
fn a_link_that_cannot_be_made_says_why_and_leaves_nothing() {
    let place = Place::new();
    let folder = place.folder("from");
    let to = place.folder("to");
    let task = Task::Link { items: vec![folder.clone()], to: to.clone(), kind: LinkKind::Hard };
    let ran = place.run(task.clone());
    assert_eq!((ran.summary.done, ran.failures.len()), (0, 1));
    assert_eq!(retry(&task, &ran.failures), Some(task));
    assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
    let kinds = place.operations.link_kinds(vec![folder], to).unwrap().next_blocking().unwrap();
    assert!(kinds.contains(&(LinkKind::Hard, Some("only_files"))) && kinds.contains(&(LinkKind::Shortcut, None)));
}

#[test]
fn copied_content_becomes_a_file_that_can_be_undone() {
    let place = Place::with_bin();
    let inside = place.folder("to");
    let save =
        |text: &str| Task::Save { inside: inside.clone(), name: "Text.txt".into(), content: text.as_bytes().into() };
    assert_eq!(place.run(save("one")).summary.made, Some(place.path("to/Text.txt")));
    assert_eq!(place.run(save("two")).summary.made, Some(place.path("to/Text (2).txt")));
    assert_eq!(place.tree("to"), ["Text (2).txt=two", "Text.txt=one"]);
    place.run(UNDO);
    place.run(UNDO);
    assert!(place.tree("to").is_empty());
    let lost = Task::Save { inside: place.path("gone"), name: "a".into(), content: b"a".as_slice().into() };
    assert_eq!(place.run(lost).summary.done, 0);
    assert!(!place.path("gone").exists());
}

#[test]
fn the_history_is_cleared_only_when_nothing_runs() {
    let mut place = Place::new();
    let (from, to) = (place.path("from.bin"), place.folder("to"));
    fs::write(&from, vec![7_u8; 200 << 20]).unwrap();
    place.run(Task::New { inside: to.clone(), name: "a".into(), kind: ItemKind::File });
    let copying = place.operations.start(Task::Copy { items: vec![from], to }).unwrap();
    copying.pause(true);
    let clearing = place.operations.start(Task::ForgetHistory).unwrap();
    assert!(matches!(clearing.next_blocking(), Some(Event::Waiting)));
    assert!(!place.history().entries.is_empty());
    copying.pause(false);
    while copying.next_blocking().is_some() {}
    while let Some(event) = clearing.next_blocking() {
        assert!(!matches!(event, Event::Finished(summary) if summary.problem.is_some()));
    }
    assert!(place.history().entries.is_empty() && place.path("to/from.bin").exists());
    place.restart();
    assert!(place.history().entries.is_empty());
}
