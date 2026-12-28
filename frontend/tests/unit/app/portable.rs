use super::*;

#[test]
fn a_copy_has_one_name_and_never_a_long_one() {
    assert_eq!(copy_name(Path::new(r"E:\Tools\Foldlark data")), copy_name(Path::new(r"e:\tools\foldlark DATA")));
    let long = copy_name(&Path::new(r"E:\").join("ü".repeat(400)).join("one"));
    assert_eq!((long.chars().count(), long.ends_with("-one")), (MOST_LETTERS, true));
}
