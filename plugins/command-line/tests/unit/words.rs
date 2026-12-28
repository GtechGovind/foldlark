use backend_core::actions::ActionId;

use super::*;

/// As Windows gives them to the program: split at spaces, without the quotes.
fn wish(arguments: &[&str]) -> Result<Wish, Wrong> {
    read(arguments.iter().map(OsString::from))
}

fn open(ask: Ask) -> Result<Wish, Wrong> {
    Ok(Wish::Do(Task { open: Some(ask), run: None }))
}

fn folder(path: &str) -> Result<Wish, Wrong> {
    open(Ask::Folder(path.into()))
}

fn select(path: &str) -> Result<Wish, Wrong> {
    open(Ask::Select(path.into()))
}

fn open_in(path: &str, select: bool, place: Where) -> Result<Wish, Wrong> {
    open(Ask::OpenIn { path: path.into(), select, place })
}

#[test]
fn paths_open_as_people_type_them() {
    assert_eq!(wish(&[r"C:\a b"]), folder(r"C:\a b"));
    assert_eq!(wish(&[r"C:\Program", "Files"]), folder(r"C:\Program Files"));
    assert_eq!(wish(&[r"C:\a\"]), wish(&[r"C:\a"]));
    assert_eq!(wish(&["C:/a/b"]), folder(r"C:\a\b"));
    assert_eq!(wish(&[r"C:\a\..\b"]), folder(r"C:\b"));
    assert_eq!(wish(&["C:"]), folder(r"C:\"));
    assert_eq!(wish(&[r"\\server\share\a"]), folder(r"\\server\share\a"));
    let here = std::env::current_dir().unwrap();
    assert_eq!(wish(&["."]), folder(here.to_str().unwrap()));
    assert_eq!(wish(&[".."]), folder(here.parent().unwrap().to_str().unwrap()));
    assert_eq!(wish(&[r"sub\x"]), folder(here.join(r"sub\x").to_str().unwrap()));
}

#[test]
fn a_slash_before_the_last_quote_takes_nothing_with_it() {
    // "C:\a b\"
    assert_eq!(wish(&["C:\\a b\""]), folder(r"C:\a b"));
    // "C:\a b\" --tab
    assert_eq!(wish(&["C:\\a b\" --tab"]), open_in(r"C:\a b", false, Where::Tab));
    // --select "C:\a b\" --run copy_path
    let run = Some(ActionId::CopyPath.action());
    assert_eq!(
        wish(&["--select", "C:\\a b\" --run copy_path"]),
        Ok(Wish::Do(Task { open: Some(Ask::Select(r"C:\a b".into())), run }))
    );
}

#[test]
fn options_say_where_and_what() {
    let path = r"C:\a";
    for (short, long, place) in
        [("-t", "--tab", Where::Tab), ("-w", "--window", Where::Window), ("-p", "--pane", Where::OtherPane)]
    {
        for option in [short, long] {
            assert_eq!(wish(&[option, path]), open_in(path, false, place));
            assert_eq!(wish(&[path, option, "-s"]), open_in(path, true, place));
        }
    }
    assert_eq!(wish(&["-s", path]), select(path));
    assert_eq!(wish(&[]), open(Ask::Window));
    assert_eq!(wish(&["-w"]), open(Ask::Window));
    // A folder with such a name.
    let odd = std::env::current_dir().unwrap().join("--tab");
    assert_eq!(wish(&["--", "--tab"]), folder(odd.to_str().unwrap()));
    assert_eq!(wish(&["C:\\a", "-h"]), Ok(Wish::Help));
    assert_eq!(wish(&["-V"]), Ok(Wish::Version));
    assert_eq!(wish(&["--actions"]), Ok(Wish::Actions));
    assert_eq!(wish(&["--add-to-path"]), Ok(Wish::Everywhere(true)));
    assert_eq!(wish(&["--remove-from-path"]), Ok(Wish::Everywhere(false)));
}

#[test]
fn the_words_of_file_explorer_work_too() {
    assert_eq!(wish(&["/select,", r"C:\a b"]), select(r"C:\a b"));
    assert_eq!(wish(&[r"/select,C:\a b\c,d.txt"]), select(r"C:\a b\c,d.txt"));
    assert_eq!(wish(&[r"/e,/root,C:\a"]), folder(r"C:\a"));
    assert_eq!(wish(&["/n"]), open(Ask::Window));
    assert_eq!(wish(&["-t", r"/select,C:\a"]), open_in(r"C:\a", true, Where::Tab));
    assert_eq!(wish(&["shell:Downloads"]), Ok(Wish::Special("shell:Downloads".into())));
}

#[test]
fn actions_are_found_by_name() {
    for name in ["copy_path", "copy-path"] {
        let run = Some(ActionId::CopyPath.action());
        assert_eq!(wish(&["--run", name]), Ok(Wish::Do(Task { open: None, run })));
        assert_eq!(wish(&["-w", "-r", name]), Ok(Wish::Do(Task { open: Some(Ask::Window), run })));
    }
}

#[test]
fn wrong_words_are_refused() {
    assert_eq!(wish(&["--tba", r"C:\a"]), Err(Wrong::Option("--tba".into())));
    assert_eq!(wish(&["--run"]), Err(Wrong::ActionMissing));
    assert_eq!(wish(&["--run", "format_disk"]), Err(Wrong::Action("format_disk".into())));
    assert_eq!(wish(&["-t", "-p", r"C:\a"]), Err(Wrong::TwoPlaces));
    for words in [&["-t"][..], &["-p"], &["-s"], &["-s", "-w"], &["-s", "--run", "delete"]] {
        assert_eq!(wish(words), Err(Wrong::PathMissing), "{words:?}");
    }
    for wrong in [Wrong::ActionMissing, Wrong::TwoPlaces, Wrong::PathMissing, Wrong::Option("x".into())] {
        assert!(!wrong.text().contains("command."), "{wrong:?}");
    }
}

#[test]
fn a_name_that_is_not_valid_text_still_opens() {
    let path = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800]);
    assert_eq!(read([path.clone()].into_iter()), open(Ask::Folder(path.into())));
}
