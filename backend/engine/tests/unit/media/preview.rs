use super::super::samples::*;
use super::*;
use std::{fs::OpenOptions, io::Write, os::windows::fs::OpenOptionsExt, path::PathBuf};

fn all(folder: &TestFolder, path: &Path) -> Vec<Preview> {
    let job = folder.engine().media.preview(path.into(), 1000, 80).unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

fn problem(folder: &TestFolder, path: &Path) -> &'static str {
    match all(folder, path).as_slice() {
        [Preview::Problem(code)] => code,
        _ => panic!("no problem found"),
    }
}

#[test]
fn a_big_picture_ends_sharp_and_a_small_file_has_no_small_copy() {
    let folder = TestFolder::new();
    let big = folder.file("big.bmp", &bmp(3000, 1500, [1, 2, 3]));
    for _ in 0..2 {
        let shown = all(&folder, &big);
        let (last, before) = shown.split_last().unwrap();
        assert!(matches!(last, Preview::Sharp(picture) if (picture.width, picture.height) == (1000, 500)));
        assert!(before.len() <= 1);
        assert!(before.iter().all(|small| matches!(small, Preview::Small(picture) if picture.width == 256)));
    }
    let small = folder.file("small.bmp", &bmp(30, 20, [1, 2, 3]));
    assert!(matches!(all(&folder, &small).as_slice(), [Preview::Sharp(picture)] if picture.width == 30));
}

#[test]
fn a_far_picture_tells_how_much_is_here_and_can_be_stopped() {
    let folder = TestFolder::new();
    let big = folder.file("big.bmp", &bmp(3000, 1500, [1, 2, 3]));
    let far = |path: PathBuf, before: fn(&Parts, &fs::Metadata, &Path)| {
        let parts = folder.engine().media.0.clone();
        let job = crate::Running::start("test", move |events, cancel| {
            let details = fs::metadata(&path).unwrap();
            before(&parts, &details, &path);
            let sharp = far_picture(&parts, &path, &details, 1000, events, cancel);
            events.send(sharp.map_or_else(Preview::Problem, Preview::Sharp));
        });
        job.unwrap()
    };
    let job = far(big.clone(), |_, _, _| {});
    let shown: Vec<_> = std::iter::from_fn(|| job.next_blocking()).collect();
    let (last, before) = shown.split_last().unwrap();
    assert!(matches!(last, Preview::Sharp(picture) if (picture.width, picture.height) == (1000, 500)));
    let size = fs::metadata(&big).unwrap().len();
    assert!(
        before
            .iter()
            .all(|event| matches!(event, Preview::Progress { done, total } if done <= total && *total == size))
    );

    // A small copy that was made before is shown at once.
    let job = far(big, |parts, details, path| {
        let wanted = [Wanted { path: path.into(), size: details.len(), modified: details.modified().ok() }];
        load_thumbnails(&wanted, THUMBNAIL_EDGE, parts.saved().unwrap(), &|| false, &mut |_| {});
    });
    assert!(matches!(job.next_blocking(), Some(Preview::Small(picture)) if picture.width == 256));
    let broken = far(folder.file("a.jpg", b"no picture"), |_, _, _| {});
    assert!(matches!(broken.next_blocking(), Some(Preview::Problem("damaged"))));
}

#[test]
fn what_cannot_be_shown_has_a_reason() {
    let folder = TestFolder::new();
    assert_eq!(problem(&folder, &folder.path("gone.txt")), "not_found");
    let job = folder.engine().media.preview(folder.path(""), 1000, 80).unwrap();
    assert!(matches!(job.next_blocking(), Some(Preview::Folder)), "it is looked through in another way");
    assert_eq!(problem(&folder, &folder.file("a.bin", &[0, 1, 2, 3, 0, 0, 7])), "no_preview");
    assert_eq!(problem(&folder, &folder.file("a.jpg", b"no picture")), "damaged");
    assert_eq!(problem(&folder, &folder.file("a.svg", &[0x1F, 0x8B, 8, 0xFF])), "no_codec");

    let used = folder.path("used.txt");
    let _held = OpenOptions::new().write(true).create_new(true).share_mode(0).open(&used).unwrap();
    assert_eq!(problem(&folder, &used), "in_use");
}

#[test]
fn a_file_only_in_the_cloud_is_never_read() {
    const OFFLINE: u32 = 0x1000;
    let folder = TestFolder::new();
    for name in ["a.txt", "a.bmp", "a.svg"] {
        let path = folder.path(name);
        let mut file = OpenOptions::new().write(true).create_new(true).attributes(OFFLINE).open(&path).unwrap();
        file.write_all(b"text").unwrap();
        drop(file);
        assert_eq!(problem(&folder, &path), "cloud_only", "{name}");
    }
}

#[test]
fn the_file_can_be_deleted_while_it_is_shown() {
    let folder = TestFolder::new();
    let path = folder.file("a.txt", b"one\ntwo");
    let engine = folder.engine();
    let job = engine.media.preview(path.clone(), 1000, 80).unwrap();
    let Some(Preview::Text(text, rows)) = job.next_blocking() else { panic!("no text") };
    assert_eq!(rows.rows.len(), 2);
    fs::remove_file(&path).unwrap();
    assert!(!path.exists());
    let wanted = super::super::RowsWanted { position: 0, columns: 80, known: (0, 1) };
    assert_eq!(engine.media.rows(text, wanted).unwrap().next_blocking().unwrap().unwrap_err(), "not_found");
}

#[test]
fn a_drawing_forgets_links_to_other_files() {
    let folder = TestFolder::new();
    let svg = r##"<svg><use href="#a"/><image xlink:href = '\\pc\a.png'/><image href="data:image/png;base64,AA"/>
        <image href="&x;"/><!-- href='# --><image href='\\pc\b.png'/><a href="unfinished"##;
    let path = folder.file("a.svg", svg.as_bytes());
    let shown = all(&folder, &path);
    let [Preview::Drawing(bytes)] = shown.as_slice() else { panic!("no drawing") };
    let expected = svg
        .replace(r"\\pc\a.png", "##########")
        .replace(r"\\pc\b.png", "##########")
        .replace("&x;", "###")
        .replace("unfinished", "##########");
    assert_eq!(std::str::from_utf8(bytes).unwrap(), expected);
}
