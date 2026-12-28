use super::{super::test_folder::TestFolder, *};
use crate::media::{IconOf, load_icon};

#[test]
fn windows_can_read_the_drawn_icon_in_every_size() {
    let folder = TestFolder::new();
    let store = folder.0.join("icons");
    let (back, front) = ([10, 60, 200], [40, 120, 250]);
    let file = colored_folder(&store, back, front).unwrap();
    assert_eq!(colored_folder(&store, back, front).unwrap(), file);
    assert_eq!(fs::read_dir(&store).unwrap().count(), 1);
    for size in [16, 32, 48, 256] {
        let picture = load_icon(IconOf::Program(&file), size).unwrap();
        assert_eq!((picture.width, picture.height), (size, size));
        let at = |x: u32, y: u32| {
            let place = ((y * size + x) * 4) as usize;
            picture.rgba[place..place + 4].to_vec()
        };
        assert_eq!(at(size / 2, size * 2 / 3), [40, 120, 250, 255], "{size}");
        assert_eq!(at(0, 0)[3], 0);
    }
}

#[test]
fn every_colour_has_its_own_file() {
    let folder = TestFolder::new();
    let one = colored_folder(&folder.0, [0, 0, 1], [2, 3, 4]).unwrap();
    assert_ne!(one, colored_folder(&folder.0, [0, 0, 2], [2, 3, 4]).unwrap());
}
