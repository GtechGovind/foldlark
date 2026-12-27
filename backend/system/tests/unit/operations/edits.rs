use super::*;
use crate::folders::test_folder::TestFolder;

fn edit(field: Field, before: Option<&str>, after: Option<&str>) -> Edit {
    Edit { field, before: before.map(str::to_owned), after: after.map(str::to_owned) }
}

#[test]
fn all_edits_are_done_or_none() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    let on = Some(ON);
    let good = vec![
        edit(Field::ReadOnly, None, on),
        edit(Field::Hidden, None, on),
        edit(Field::Origin, None, Some("[ZoneTransfer]\r\nZoneId=3\r\n")),
    ];
    apply_edits(&file, &good).unwrap();
    assert!(has_edits(&file, &good));
    // A text file cannot keep a title, so nothing else changes either.
    let title = Field::Detail("System.Title".into());
    let bad = [edit(Field::ReadOnly, on, None), edit(title, None, Some("x")), edit(Field::Hidden, on, None)];
    assert_eq!(apply_edits(&file, &bad), Err(OperationError::NotKept));
    assert!(has_edits(&file, &good));
    let back: Vec<_> = good.into_iter().map(Edit::reversed).collect();
    apply_edits(&file, &back).unwrap();
    assert!(has_edits(&file, &back));
}

#[test]
fn a_read_only_file_says_so() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    apply_edits(&file, &[edit(Field::ReadOnly, None, Some(ON))]).unwrap();
    let mark = edit(Field::Origin, None, Some("ZoneId=3"));
    assert_eq!(apply_edits(&file, &[mark]), Err(OperationError::ReadOnly));
    apply_edits(&file, &[edit(Field::ReadOnly, Some(ON), None)]).unwrap();
}
