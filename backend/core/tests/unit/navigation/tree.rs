use super::*;

fn paths(all: &[&str]) -> Vec<ItemPath> {
    all.iter().map(|path| (*path).into()).collect()
}

fn lines(tree: &Tree) -> Vec<String> {
    tree.branches().iter().map(|one| format!("{}{}", "-".repeat(one.depth), one.path.display())).collect()
}

fn tree() -> Tree {
    let mut tree = Tree::default();
    tree.set_roots(&paths(&[r"C:\", r"D:\"]));
    tree
}

#[test]
fn it_opens_one_level_at_a_time_on_the_way_to_a_folder() {
    let mut tree = tree();
    let target = Path::new(r"d:\Work\2026\May");
    assert_eq!(tree.next_to(target), Some(r"D:\".into()));
    assert!(tree.open(Path::new(r"D:\")));
    // Nothing more until its folders are there.
    assert!(!tree.open(Path::new(r"D:\")));
    assert_eq!(tree.next_to(target), None);
    tree.fill(Path::new(r"D:\"), &paths(&[r"D:\Photos", r"D:\Work"]));
    assert_eq!(tree.next_to(target), Some(r"D:\Work".into()));
    tree.open(Path::new(r"D:\Work"));
    tree.fill(Path::new(r"D:\Work"), &paths(&[r"D:\Work\2026"]));
    tree.open(Path::new(r"D:\Work\2026"));
    // The folder itself is hidden, so the closest one stands for it.
    tree.fill(Path::new(r"D:\Work\2026"), &[]);
    assert_eq!(tree.next_to(target), None);
    assert_eq!(tree.nearest(target), Some(4));
    assert_eq!(lines(&tree), [r"C:\", r"D:\", r"-D:\Photos", r"-D:\Work", r"--D:\Work\2026"]);
    assert_eq!(tree.branches()[4].state, BranchState::Empty);
    assert_eq!((tree.parent(4), tree.parent(3), tree.parent(1)), (Some(3), Some(1), None));
}

#[test]
fn closing_takes_everything_below_and_reading_again_keeps_what_is_open() {
    let mut tree = tree();
    for (path, below) in [(r"C:\", vec![r"C:\a", r"C:\b"]), (r"C:\b", vec![r"C:\b\x"])] {
        tree.open(Path::new(path));
        tree.fill(Path::new(path), &paths(&below));
    }
    // A new folder, one that is gone, and one that is still open.
    tree.fill(Path::new(r"C:\"), &paths(&[r"C:\B", r"C:\c"]));
    assert_eq!(lines(&tree), [r"C:\", r"-C:\b", r"--C:\b\x", r"-C:\c", r"D:\"]);
    // A drive that comes changes nothing in the others.
    tree.set_roots(&paths(&[r"C:\", r"D:\", r"E:\"]));
    assert_eq!(tree.branches().len(), 6);
    assert_eq!(tree.opened(), paths(&[r"C:\", r"C:\b"]));
    tree.close(Path::new(r"C:\"));
    assert_eq!(lines(&tree), [r"C:\", r"D:\", r"E:\"]);
    // The answer comes too late.
    tree.fill(Path::new(r"C:\"), &paths(&[r"C:\a"]));
    assert_eq!(tree.branches().len(), 3);
}

#[test]
fn many_folders_are_no_problem() {
    let mut tree = tree();
    tree.open(Path::new(r"C:\"));
    let many: Vec<ItemPath> = (0..50_000).map(|number| format!(r"C:\{number}").into()).collect();
    tree.fill(Path::new(r"C:\"), &many);
    assert_eq!(tree.branches().len(), 50_002);
    assert_eq!(tree.nearest(Path::new(r"C:\49999\x")), Some(50_000));
}
