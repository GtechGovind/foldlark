use std::fs;

use super::{super::test_folder::TestFolder, *};

#[test]
fn everything_inside_is_counted_and_links_are_not_followed() {
    let folder = TestFolder::new();
    let deep = folder.0.join("a").join("b");
    fs::create_dir_all(&deep).unwrap();
    // Large enough to have room of its own on the drive.
    fs::write(deep.join("large.bin"), vec![1; 100_000]).unwrap();
    fs::write(folder.0.join("a").join("dot."), "12345").unwrap();
    let single = folder.0.join("single.bin");
    fs::write(&single, vec![1; 50_000]).unwrap();
    // A junction back to the top would never end.
    let link = folder.0.join("a").join("link");
    let plain = |path: &Path| path.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", &plain(&link), &plain(&folder.0)])
        .output()
        .unwrap();
    assert!(made.status.success());

    let mut steps = 0;
    let items = [folder.0.join("a"), single, folder.0.join("gone")];
    let sum = sum_up(&items, &|| false, &mut |_| steps += 1).unwrap();
    assert_eq!((sum.files, sum.folders, sum.size, sum.unread), (3, 3, 150_005, 0));
    assert!(sum.on_disk > 0);
    assert_eq!(steps, 5, "each item, then the folders a and b");
    fs::remove_dir(&link).unwrap();
}

#[test]
fn it_stops_at_once() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    assert_eq!(sum_up(&[folder.0.clone(), file], &|| true, &mut |_| {}), None);
}

#[test]
fn a_bad_path_is_said_to_be_missing_from_the_sum() {
    let sum = sum_up(&["not a full path".into()], &|| false, &mut |_| {}).unwrap();
    assert_eq!(sum, Sum { unread: 1, ..Sum::default() });
}
