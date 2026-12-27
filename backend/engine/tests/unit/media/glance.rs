use std::fs;

use super::super::samples::*;
use super::*;

#[test]
fn a_glance_shows_a_picture_or_the_first_lines() {
    let folder = TestFolder::new();
    let media = folder.engine().media;
    let glance = |path: PathBuf| media.glance(path, 100, 10, 3).unwrap().next_blocking();

    let photo = folder.file("a.bmp", &bmp(400, 200, [1, 2, 3]));
    let Some(Glance::Picture(picture)) = glance(photo) else { panic!("no picture") };
    assert_eq!((picture.width, picture.height, &picture.pixels[..3]), (100, 50, &[1, 2, 3][..]));

    let text = folder.file("a.txt", b"one\ntwo is much longer\nthree\nfour");
    let Some(Glance::Text(rows)) = glance(text) else { panic!("no text") };
    assert_eq!(rows.iter().map(|row| &**row).collect::<Vec<_>>(), ["one", "two is muc", "h longer"]);

    let svg = folder.file("a.svg", b"<svg/>");
    assert!(matches!(glance(svg), Some(Glance::Drawing(bytes)) if bytes == b"<svg/>"));

    for nothing in [folder.file("a.bin", &[0, 1, 2, 0, 0]), folder.file("empty.txt", b" \n"), folder.path("gone")] {
        assert!(glance(nothing).is_none());
    }
}

#[test]
fn only_a_folder_of_pictures_shows_one() {
    let folder = TestFolder::new();
    let media = folder.engine().media;
    let inside = folder.path("inside");
    fs::create_dir(&inside).unwrap();
    fs::write(inside.join("a.txt"), "text").unwrap();
    let glance = || media.glance(inside.clone(), 100, 10, 3).unwrap().next_blocking();
    assert!(glance().is_none());
    fs::write(inside.join("b.bmp"), bmp(40, 20, [1, 2, 3])).unwrap();
    assert!(glance().is_none(), "half of it is something else");
    fs::write(inside.join("c.bmp"), bmp(40, 20, [1, 2, 3])).unwrap();
    assert!(matches!(glance(), Some(Glance::Picture(picture)) if picture.width == 40));
}
