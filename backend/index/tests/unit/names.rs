use super::*;

fn entry(name: &str, size: u64, flags: u8) -> Entry {
    Entry { name: name.into(), size, modified: 7, flags, file: 0 }
}

fn all(names: &Names, folder: u32) -> Vec<(PathBuf, Item)> {
    let mut found = Vec::new();
    for id in names.children(folder) {
        found.push((names.path(id, Path::new("R:\\")), names.item(id)));
        if names.is_folder(id) {
            found.extend(all(names, id));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[test]
fn a_folder_can_be_renamed_removed_and_packed_with_everything_inside() {
    let mut names = Names::new();
    let docs = names.add(ROOT, &entry("Docs", 0, FOLDER)).unwrap();
    let old = names.add(ROOT, &entry("Old", 0, FOLDER)).unwrap();
    let deep = names.add(docs, &entry("Deep", 0, FOLDER)).unwrap();
    names.add(deep, &entry("Big.iso", 5_000_000_000, 0)).unwrap();
    names.add(old, &entry("gone.txt", 3, 0)).unwrap();
    assert_eq!(names.find(Path::new("docs\\DEEP\\big.iso")), Some(4));

    names.rename_folder(docs, OsStr::new("Papers"));
    assert_eq!(names.find(Path::new("Docs")), None);
    names.remove(ROOT, &[old]);
    assert_eq!((names.count(), names.removed), (3, 3));

    let packed = names.compact();
    assert_eq!((packed.count(), packed.removed), (3, 0));
    assert_eq!(all(&packed, ROOT), all(&names, ROOT));
    let big = packed.find(Path::new("Papers\\Deep\\Big.iso")).unwrap();
    assert_eq!(packed.path(big, Path::new("R:\\")), Path::new("R:\\Papers\\Deep\\Big.iso"));
    assert_eq!(packed.item(big).size, 5_000_000_000);
    assert_eq!(packed.depths[big as usize], 3);
}

#[test]
fn a_file_is_not_searched_for_children() {
    let mut names = Names::new();
    names.add(ROOT, &entry("a", 0, 0)).unwrap();
    assert_eq!(names.find(Path::new("a\\b")), None);
}
