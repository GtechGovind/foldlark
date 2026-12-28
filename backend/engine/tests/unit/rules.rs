use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

use super::*;
use crate::operations::{Task, test_place::Place as Files};

fn rules(folder: PathBuf, names: &str, to: &str) -> FolderRules {
    FolderRules { folder, as_they_arrive: true, rules: vec![SortRule { names: names.into(), to: to.into() }] }
}

fn until(what: impl Fn() -> bool) {
    let started = Instant::now();
    while !what() {
        assert!(started.elapsed() < Duration::from_secs(40), "it took too long");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Starts to follow, and returns once new files are heard.
fn follow(files: &Files, all: Vec<FolderRules>, folder: &Path) -> Running<RulesNews> {
    let running = Rules::new(&files.operations).follow(all).unwrap();
    // The first new file proves it.
    let mut number = 0;
    let started = Instant::now();
    loop {
        let name = format!("start {number}.probe");
        fs::write(folder.join(&name), "x").unwrap();
        thread::sleep(Duration::from_secs(4));
        if !folder.join(&name).exists() {
            return running;
        }
        number += 1;
        assert!(started.elapsed() < Duration::from_secs(60));
    }
}

#[test]
fn a_trial_shows_where_files_would_go_and_moves_nothing() {
    let files = Files::new();
    for name in ["a.pdf", "b.PDF", "c.txt", "d.pdf.part"] {
        files.file(&format!("in/{name}"), name);
    }
    files.folder("in/folder.pdf");
    let folder = files.path("in");
    let trial = |all| Rules::new(&files.operations).trial(folder.clone(), all).unwrap().next_blocking().unwrap();
    let found = trial(vec![rules(folder.clone(), "*.pdf", "papers")]).unwrap();
    let expected = ["a.pdf", "b.PDF"].map(|name| (folder.join(name), folder.join("papers").join(name)));
    assert_eq!((found.moves(), found.stay), (expected.to_vec(), 1));
    assert!(!folder.join("papers").exists());

    let out = files.path("out").to_str().unwrap().to_owned();
    let back = vec![rules(folder.clone(), "*", &out), rules(files.path("out"), "*.pdf", folder.to_str().unwrap())];
    let found = trial(back).unwrap();
    assert_eq!(found.moves().len(), 1);
    assert!(found.lines[..2].iter().all(|line| line.to == Err("circle")));
    let gone = Rules::new(&files.operations).trial(files.path("gone"), Vec::new()).unwrap();
    assert_eq!(gone.next_blocking(), Some(Err("not_found")));
}

#[test]
fn only_new_and_complete_files_are_sorted_and_undo_holds() {
    let files = Files::new();
    let folder = files.folder("in");
    files.file("in/old.txt", "old");
    let mut set = rules(folder.clone(), "*.txt", "sorted");
    set.rules.push(SortRule { names: "*.probe".into(), to: "probes".into() });
    let running = follow(&files, vec![set], &folder);

    // Like a browser: another name until it is complete.
    files.file("in/new.txt.part", "new");
    fs::rename(folder.join("new.txt.part"), folder.join("new.txt")).unwrap();
    until(|| folder.join("sorted/new.txt").exists());
    // An old file that is edited, or gets another name, stays.
    files.file("in/old.txt", "edited");
    fs::rename(folder.join("old.txt"), folder.join("older.txt")).unwrap();
    // Someone still writes to this one.
    let writer = fs::File::create(folder.join("open.txt")).unwrap();
    thread::sleep(Duration::from_secs(4));
    assert!(folder.join("older.txt").exists() && folder.join("open.txt").exists());
    drop(writer);
    until(|| folder.join("sorted/open.txt").exists());

    // What the user takes back is not taken away again.
    assert_eq!(files.run(Task::Undo(None)).summary.done, 1);
    assert!(folder.join("open.txt").exists());
    thread::sleep(Duration::from_secs(4));
    assert!(folder.join("open.txt").exists());
    drop(running);
}

#[test]
fn rules_that_send_a_file_back_and_forth_move_nothing() {
    let files = Files::new();
    let (one, two) = (files.folder("one"), files.folder("two"));
    let mut first = rules(one.clone(), "*.txt", two.to_str().unwrap());
    first.rules.push(SortRule { names: "*.probe".into(), to: "probes".into() });
    let running = follow(&files, vec![first, rules(two, "*.txt", one.to_str().unwrap())], &one);
    files.file("one/a.txt", "a");
    let mut news = Vec::new();
    while news.last() != Some(&RulesNews::Stays("circle")) {
        news.push(running.next_blocking().unwrap());
    }
    assert_eq!(files.read("one/a.txt"), "a");
}
