use std::os::windows::ffi::OsStringExt;

use backend_core::actions::ACTIONS;
use backend_system::shell::instance::Where;

use super::*;

#[test]
fn a_new_copy_gets_the_words_of_file_explorer() {
    let of = |ask: Ask| arguments(&ask).map(|argument| argument.into_string().unwrap());
    let path = PathBuf::from(r"C:\a b\c,d.txt");
    assert_eq!(of(Ask::Window), None);
    assert_eq!(of(Ask::Folder(path.clone())).unwrap(), r"C:\a b\c,d.txt");
    assert_eq!(of(Ask::Select(path.clone())).unwrap(), r"/select,C:\a b\c,d.txt");
    let open_in = |select| Ask::OpenIn { path: path.clone(), select, place: Where::OtherPane };
    assert_eq!(of(open_in(true)).unwrap(), r"/select,C:\a b\c,d.txt");
    assert_eq!(of(open_in(false)).unwrap(), r"C:\a b\c,d.txt");
    // A name that is not valid text cannot stand behind a word.
    let odd = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800]);
    assert_eq!(arguments(&Ask::Select(odd.clone().into())), Some(odd));
}

#[test]
fn every_trouble_has_words_and_none_is_a_code() {
    let troubles = [
        Trouble::NotFound(r"C:\gone".into()),
        Trouble::OtherVersion,
        Trouble::NoAnswer,
        Trouble::NotInstalled,
        Trouble::NotStarted,
    ];
    for trouble in troubles {
        assert!(!trouble.text().contains("command."), "{trouble:?}");
    }
    let from_the_app = ["no_window", "question_open", "loading", "not_selected", "unknown_action"];
    let needs = ACTIONS.iter().flat_map(|action| action.needs).map(|needs| needs.code());
    for code in needs.chain(from_the_app) {
        assert!(reason(code) != code && !reason(code).contains('('), "{code}: {}", reason(code));
    }
    // A newer app may have others. They come from outside, so nothing in them reaches the terminal as it is.
    assert_eq!(reason("new_reason"), "This is not possible now (new_reason).");
    assert!(!reason("\u{1b}[2J").contains('\u{1b}'));
}
