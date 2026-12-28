use super::*;
use backend_core::items::ItemKind;

fn item(name: &str) -> Item {
    Item {
        name: name.into(),
        kind: ItemKind::File,
        size: 0,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    }
}

#[test]
fn a_silent_server_is_given_up_after_a_while_and_others_are_heard_meanwhile() {
    let (mut names, mut quiet) = (Vec::new(), 0);
    let started = Instant::now();
    let work = |_: &dyn Fn() -> bool, on_batch: &mut dyn FnMut(Vec<Item>)| {
        on_batch(vec![item("one")]);
        // Like a server whose cable was pulled.
        thread::sleep(Duration::from_secs(5));
        Ok(Some(1))
    };
    let result = patiently(Duration::from_millis(400), work, &|| false, &mut |items| {
        quiet += usize::from(items.is_empty());
        names.extend(items.into_iter().map(|item| item.name));
    });
    assert_eq!(result, Err(FolderError::TimedOut));
    assert_eq!(names, ["one"]);
    assert!(quiet > 0, "nothing else could be done meanwhile");
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn stopping_does_not_wait_for_the_server() {
    let started = Instant::now();
    let work = |_: &dyn Fn() -> bool, _: &mut dyn FnMut(Vec<Item>)| {
        thread::sleep(Duration::from_secs(5));
        Ok(Some(0))
    };
    let stopped = || started.elapsed() > Duration::from_millis(50);
    assert_eq!(patiently(ANSWER_LIMIT, work, &stopped, &mut |_| {}), Ok(None));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_server_that_answers_gives_everything() {
    let folder = super::super::test_folder::TestFolder::new();
    std::fs::write(folder.0.join("a.txt"), "a").unwrap();
    let mut names = Vec::new();
    // The same reading, only through the other thread.
    let count =
        read_far(&folder.0, true, &|| false, &mut |items| names.extend(items.into_iter().map(|item| item.name)));
    assert_eq!(count, Ok(Some(1)));
    assert_eq!(names, ["a.txt"]);
}
