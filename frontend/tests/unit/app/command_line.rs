use super::*;

/// As Windows gives them to the program: split at spaces, without the quotes.
fn wish(arguments: &[&str]) -> Wish {
    read(arguments.iter().map(OsString::from))
}

fn folder(path: &str) -> Wish {
    Wish::App(Ask::Folder(path.into()))
}

fn select(path: &str) -> Wish {
    Wish::App(Ask::Select(path.into()))
}

#[test]
fn folders_and_drives_open() {
    assert_eq!(wish(&[r"C:\a b\c,d"]), folder(r"C:\a b\c,d"));
    assert_eq!(wish(&[r"C:\Program", r"Files"]), folder(r"C:\Program Files"));
    // From "C:\" in quotes, where the last quote counts as a part of the name.
    assert_eq!(wish(&["C:\""]), folder(r"C:\"));
    assert_eq!(wish(&[r"\\server\share\a"]), folder(r"\\server\share\a"));
    assert_eq!(wish(&["sub"]), Wish::App(Ask::Folder(std::path::absolute("sub").unwrap())));
}

#[test]
fn the_words_of_file_explorer_are_understood() {
    for arguments in [&[][..], &["/e"], &["/n,/e"], &["/e,"], &[""]] {
        assert_eq!(wish(arguments), Wish::App(Ask::Window), "{arguments:?}");
    }
    assert_eq!(wish(&[r"/select,C:\a b\c,d.txt"]), select(r"C:\a b\c,d.txt"));
    assert_eq!(wish(&["/select,", r"C:\a b"]), select(r"C:\a b"));
    assert_eq!(wish(&[r"/n,/E,/Select,C:\a"]), select(r"C:\a"));
    assert_eq!(wish(&[r"/e,/root,C:\a"]), folder(r"C:\a"));
    assert_eq!(wish(&[r"/root,C:\a,/select,C:\a\b"]), select(r"C:\a\b"));
}

#[test]
fn autoplay_opens_the_page_for_cameras() {
    assert_eq!(wish(&["--import"]), Wish::App(Ask::Import));
}

#[test]
fn special_places_are_for_file_explorer() {
    let control_panel = "shell:ControlPanelFolder";
    assert_eq!(wish(&[control_panel]), Wish::App(Ask::Folder(control_panel.into())));
    assert_eq!(wish(&["shell:Fonts"]), Wish::Special("shell:Fonts".into()));
    assert_eq!(
        wish(&["/e,::{645FF040-5081-101B-9F08-00AA002F954E}"]),
        Wish::App(Ask::Folder("::{645FF040-5081-101B-9F08-00AA002F954E}".into()))
    );
    assert_eq!(wish(&[r"\\server"]), Wish::Special(r"\\server".into()));
}

#[test]
fn our_own_words_do_one_thing() {
    assert_eq!(wish(&["--background"]), Wish::App(Ask::Ready));
    assert_eq!(wish(&["--give-back"]), Wish::GiveBack);
}

#[test]
fn a_name_that_is_not_valid_text_still_opens() {
    use std::os::windows::ffi::OsStringExt;
    let path = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800]);
    assert_eq!(read([path.clone()].into_iter()), Wish::App(Ask::Folder(path.into())));
}

#[test]
fn a_private_window_is_asked_for_by_one_word() {
    assert_eq!(wish(&["--private"]), Wish::Private);
    assert_eq!(wish(&[r"C:\--private"]), folder(r"C:\--private"));
}
