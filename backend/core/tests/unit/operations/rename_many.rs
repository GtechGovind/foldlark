use std::{collections::BTreeMap, time::Instant};

use super::*;

const FOLDER: &str = r"C:\photos";

fn new_names(pairs: &[(&str, &str)]) -> Vec<NewName> {
    pairs.iter().map(|(from, to)| (Path::new(FOLDER).join(from), (*to).to_owned())).collect()
}

fn names(all: &[&str]) -> Names {
    let mut names = Names::default();
    names.add(Path::new(FOLDER), all.iter().copied());
    names
}

fn codes(pairs: &[(&str, &str)], there: &[&str]) -> Vec<Option<&'static str>> {
    let errors = check_names(&new_names(pairs), &names(there));
    errors.into_iter().map(|error| error.map(|error| error.code())).collect()
}

/// Does the steps on a pretend folder that refuses a taken name, and returns what each file is called now.
fn carry_out(steps: &[Step], there: &[&str]) -> BTreeMap<String, String> {
    let mut files: BTreeMap<String, String> = there.iter().map(|name| (fold(name), (*name).to_owned())).collect();
    for step in steps {
        let Step::Rename { from, to } = step else { panic!("{step:?}") };
        let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_owned();
        let was = files.remove(&fold(&name(from))).expect("the file is there");
        assert!(files.insert(fold(&name(to)), was).is_none(), "{} was taken", name(to));
    }
    files
}

#[test]
fn clashes_and_bad_names_are_found_for_each_item() {
    let there = ["a", "b", "c", "d"];
    let taken = Some("name_taken");
    assert_eq!(codes(&[("a", "x"), ("b", "X")], &there), [taken, taken]);
    assert_eq!(codes(&[("a", "D"), ("b", "y")], &there), [taken, None]);
    assert_eq!(codes(&[("a", "b"), ("b", "b")], &there), [taken, taken]);
    assert_eq!(
        codes(&[("a", "nul"), ("b", "?"), ("c", "")], &there)[..],
        [Some("reserved_name"), Some("forbidden_character"), Some("empty_name")]
    );
    // Two lines for one file.
    assert_eq!(codes(&[("a", "x"), ("a", "y")], &there), [None, taken]);
}

#[test]
fn names_that_others_give_up_and_new_capitals_are_free() {
    let there = ["a", "b", "c"];
    assert_eq!(codes(&[("a", "b"), ("b", "a")], &there), [None, None]);
    assert_eq!(codes(&[("a", "A"), ("b", "c"), ("c", "d")], &there), [None, None, None]);
    // An odd old name that is not changed is no problem.
    assert_eq!(codes(&[("nul", "nul")], &["nul"]), [None]);
}

#[test]
fn chains_and_circles_never_meet_a_taken_name() {
    let there = ["a", "b", "c", "d", "e.txt", "f.txt", "g"];
    let pairs = [("a", "b"), ("b", "c"), ("c", "d"), ("d", "D2"), ("e.txt", "f.txt"), ("f.txt", "e.txt"), ("g", "G")];
    assert_eq!(codes(&pairs, &there), [None; 7]);
    let steps = rename_steps(&new_names(&pairs), &names(&there));
    let now = carry_out(&steps, &there);
    for (from, to) in pairs {
        assert_eq!(now[&fold(to)], from);
    }
    // One extra step for the circle, and the parts that belong together are together.
    assert_eq!(steps.len(), 8);
    let mut lengths: Vec<usize> = linked(&steps).into_iter().map(|part| part.len()).collect();
    lengths.sort_unstable();
    assert_eq!(lengths, [1, 3, 4]);
}

#[test]
fn the_steps_can_be_taken_back_in_the_same_parts() {
    let there = ["a", "b", "c", "x"];
    let pairs = [("a", "b"), ("b", "c"), ("c", "a"), ("x", "y")];
    let steps = rename_steps(&new_names(&pairs), &names(&there));
    let turn = |step: &Step| Step::Rename { from: step.target().unwrap().into(), to: step.source().unwrap().into() };
    let back: Vec<Step> = steps.iter().rev().map(turn).collect();
    assert_eq!(linked(&back).len(), linked(&steps).len());
    let both = [steps, back].concat();
    assert!(carry_out(&both, &there).iter().all(|(name, was)| *name == fold(was)));
}

#[test]
fn things_inside_a_folder_come_before_the_folder() {
    let items = new_names(&[("in", "out"), (r"in\a", "b"), (r"in\deep\c", "d")]);
    let mut names = names(&["in"]);
    names.add(&Path::new(FOLDER).join("in"), ["a", "deep"]);
    names.add(&Path::new(FOLDER).join(r"in\deep"), ["c"]);
    let steps = rename_steps(&items, &names);
    let from: Vec<_> = steps.iter().map(|step| step.source().unwrap().to_owned()).collect();
    assert_eq!(from, [2, 1, 0].map(|at| items[at].0.clone()));
}

#[test]
fn ten_thousand_names_are_checked_at_once() {
    let there: Vec<String> = (0..10_000).map(|at| format!("holiday photo {at}.jpg")).collect();
    let all: Vec<&str> = there.iter().map(String::as_str).collect();
    // Everyone takes the name of the next one, in one large circle.
    let pairs: Vec<(&str, &str)> = (0..all.len()).map(|at| (all[at], all[(at + 1) % all.len()])).collect();
    let (items, names) = (new_names(&pairs), names(&all));
    let started = Instant::now();
    assert!(check_names(&items, &names).iter().all(Option::is_none));
    let took = started.elapsed();
    println!("checking 10,000 names took {took:?} in this build");
    // The goal is 100 ms in the finished program. A test build is several times slower.
    assert!(took.as_millis() < 1500, "{took:?}");
    assert_eq!(rename_steps(&items, &names).len(), 10_001);
}
