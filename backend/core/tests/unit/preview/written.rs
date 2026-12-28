use super::*;

#[test]
fn only_languages_with_spaces_get_them() {
    assert_eq!(line_of(["Hello", "world"]), "Hello world");
    assert_eq!(line_of(["東", "京", "タワー"]), "東京タワー");
    assert_eq!(line_of(["서울", "타워"]), "서울 타워");
    assert_eq!(line_of(["東京", "Tower"]), "東京 Tower");
    assert_eq!(line_of([]), "");
}
