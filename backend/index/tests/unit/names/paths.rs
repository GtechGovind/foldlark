use super::*;
use crate::drive::list::{Entry, FOLDER};

#[test]
fn a_path_is_the_same_as_the_one_on_the_disk() {
    let mut names = Names::new();
    let mut add = |parent, name: &str| {
        names.add(parent, &Entry { name: name.into(), size: 0, modified: 0, flags: FOLDER, file: 0 }).unwrap()
    };
    let work = add(ROOT, "Work");
    let old = add(work, "Größe 2024");
    let deep = add(old, "deep");
    let other = add(ROOT, "Other");
    let root = Path::new("R:\\");
    for typed in
        ["path:work", r"path:work\\GRÖSSE", r"path:r:\work\größe", "path:2024/deep", "path:o path:2024", r"path:r:\"]
    {
        let words = Words::parse(typed).unwrap();
        let (paths, mut room) = (Paths::new(root, names.parents.len()), Vec::new());
        // The deepest first, so that the folders around it are asked for by it.
        for folder in [deep, other, old, work, ROOT, deep] {
            let right = words.is_in(&names.path(folder, root));
            assert_eq!(paths.has(&names, folder, &words, &mut room), right, "{typed} {folder}");
        }
    }
    let has = |typed: &str| Paths::new(root, 9).has(&names, deep, &Words::parse(typed).unwrap(), &mut Vec::new());
    assert!(has("path:work") && has(r"path:r:\work\größe") && has("path:2024/deep") && !has("path:other"));
}
