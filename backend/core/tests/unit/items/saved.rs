use super::super::names::tests::file;
use super::*;

#[test]
fn a_saved_selection_finds_the_same_names() {
    let items = ["a", "b", "c", "odd\u{FFFD}"].map(file);
    let mut selection = Selection::default();
    selection.all(&[0, 1, 2, 3]);
    selection.focus(&[0, 1, 2, 3], 1);
    let saved = selection.save(&items);

    // Listed again: "a" is gone, "c" is hidden and there is a new item.
    let items = ["new", "c", "b", "odd\u{FFFD}"].map(file);
    let visible = [0, 2, 3];
    let restored = Selection::restore(&saved, &items, &visible);
    assert_eq!(restored.selected(&visible).collect::<Vec<_>>(), [2]);
    assert_eq!(restored.count(), 1);
    assert_eq!(restored.focused_row(&visible), Some(1));
}

#[test]
fn a_name_that_is_not_valid_text_never_selects_a_file_that_looks_the_same() {
    let items = ["odd\u{FFFD}", "odd\u{FFFD}"].map(file);
    // Going up saves the folder it came from without looking at the other items.
    let name = "odd\u{FFFD}".to_string();
    let saved = SavedSelection { names: vec![name.clone()], focused: Some(name) };
    let restored = Selection::restore(&saved, &items, &[0, 1]);
    assert_eq!((restored.count(), restored.focused_row(&[0, 1])), (0, None));
}
