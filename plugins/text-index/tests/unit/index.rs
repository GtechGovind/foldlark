use super::*;
use backend_core::search::Words;

fn asked(typed: &str) -> Option<String> {
    query(Words::parse(typed).unwrap().inside().unwrap())
}

#[test]
fn words_become_threes_of_letters_and_never_commands() {
    assert_eq!(asked("text:word"), Some(r#""ord" AND "wor""#.into()));
    assert_eq!(asked("text:abc xy"), Some(r#""abc""#.into()), "the short one is checked in the file");
    assert_eq!(asked("text:OR NOT*"), Some(r#""NOT" AND "OT*""#.into()));
    assert_eq!(asked("text:xy"), None);
    assert_eq!(asked("pattern:abc"), None);
}
