use super::{
    super::{Question, Reply, Task, test_place::Place},
    *,
};

fn many(place: &Place, count: usize) -> Task {
    for number in 0..count {
        place.file(&format!("from/{}/{number}.txt", number % 5), "x");
    }
    Task::Copy { items: vec![place.path("from")], to: place.folder("to") }
}

#[test]
fn a_busy_file_is_told_before_a_big_copy_and_the_rest_can_be_done() {
    let place = Place::new();
    let task = many(&place, BIG_ITEMS);
    let _busy = File::options().read(true).share_mode(0).open(place.path("from/2/7.txt")).unwrap();
    let ran = place.run_with(task.clone(), |_| Reply::No);
    let [Question::Trouble(trouble)] = &ran.questions[..] else { panic!("{:?}", ran.questions) };
    let expected =
        Failure { path: place.path("from/2/7.txt"), to: Some(place.path("to/from/2/7.txt")), code: "in_use" };
    assert_eq!((trouble.room, &trouble.items[..]), (None, &[expected.clone()][..]));
    // Nothing was written.
    assert_eq!((ran.summary.done, place.tree("to")), (0, Vec::new()));
    assert!(place.history().entries.is_empty());

    let ran = place.run_with(task, |_| Reply::Yes);
    assert_eq!(ran.failures, [expected]);
    assert_eq!(place.tree("to").iter().filter(|name| name.ends_with("=x")).count(), BIG_ITEMS - 1);
}

#[test]
fn a_small_or_fine_copy_asks_nothing() {
    let place = Place::new();
    let small = many(&place, 20);
    let busy = File::options().read(true).share_mode(0).open(place.path("from/2/7.txt")).unwrap();
    assert_eq!(place.run(small).failures.len(), 1);
    drop(busy);
    let other = Place::new();
    assert_eq!(other.run(many(&other, BIG_ITEMS)).summary.done, 1);
}

#[test]
fn room_size_and_length_are_known_from_numbers_alone() {
    let file = |to: String, size| Entry { from: r"C:\a".into(), to: to.into(), size };
    let small_drive = WorkDrive { root: "X:".into(), speed: Speed::Fast, clones: false, largest_file: u32::MAX.into() };
    assert_eq!(will_fail(&file(r"X:\a".into(), 5 << 30), &small_drive), Some("file_too_large"));
    assert_eq!(will_fail(&file(r"X:\a".into(), 4 << 20), &small_drive), None);
    assert_eq!(will_fail(&file(format!(r"X:\{}", r"abc\".repeat(9_000)), 1), &small_drive), Some("path_too_long"));
}
