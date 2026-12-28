use super::*;

#[test]
fn it_says_what_was_copied_and_which_language_is_missing() {
    assert_eq!(words_for("", &[]), "There is no text in this picture.");
    assert_eq!(words_for("one", &[]), "1 line copied.");
    assert_eq!(words_for("one\r\ntwo", &[]), "2 lines copied.");
    let missing = ["Hindi".to_string(), "Latin".to_string()];
    assert_eq!(words_for("", &missing), "Windows cannot read this language in pictures yet: Hindi, Latin");
    assert_eq!(
        words_for("one", &missing[..1]),
        "1 line copied. Windows cannot read this language in pictures yet: Hindi"
    );
}

#[test]
fn a_file_that_is_not_here_has_no_closer_look() {
    assert!(can_look_closer(&Content::Problem("no_preview")) && can_look_closer(&Content::Problem("damaged")));
    for code in ["cloud_only", "not_found", "access_denied", "in_use", "folder"] {
        assert!(!can_look_closer(&Content::Problem(code)), "{code}");
    }
}
