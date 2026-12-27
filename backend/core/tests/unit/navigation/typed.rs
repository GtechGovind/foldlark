use super::*;

fn variable(name: &str) -> Option<String> {
    match name.to_lowercase().as_str() {
        "appdata" => Some(r"C:\Users\a\AppData".into()),
        "home" => Some(r"D:\Home".into()),
        _ => None,
    }
}

fn read(text: &str) -> Option<(List, String)> {
    read_typed(text, Some(Path::new(r"C:\here")), &variable).map(|typed| (typed.list, typed.start))
}

fn folders(path: &str, start: &str) -> Option<(List, String)> {
    Some((List::Folders(path.into()), start.into()))
}

#[test]
fn a_path_is_a_folder_and_the_start_of_a_name() {
    assert_eq!(read(r"D:\Pho"), folders(r"D:\", "pho"));
    assert_eq!(read(r"D:\Photos\"), folders(r"D:\Photos", ""));
    assert_eq!(read("D:/Photos/20"), folders(r"D:\Photos", "20"));
    assert_eq!(read("\"D:\\My Files\\a\""), folders(r"D:\My Files", "a"));
    assert_eq!(read(r"\\?\C:\Win"), folders(r"\\?\C:\", "win"));
    assert_eq!(read(""), None);
    assert_eq!(read("D:"), None);
}

#[test]
fn a_name_alone_is_looked_for_in_the_open_folder() {
    assert_eq!(read("Pho"), Some((List::Here(r"C:\here".into()), "pho".into())));
    assert_eq!(read_typed("Pho", None, &variable), None);
}

#[test]
fn names_of_windows_have_lists_of_their_own() {
    assert_eq!(read("%app"), Some((List::Variables, "%app".into())));
    assert_eq!(read(r"%APPDATA%\Mic"), folders(r"C:\Users\a\AppData", "mic"));
    assert_eq!(read("shell:Sta"), Some((List::Special, "shell:sta".into())));
}

#[test]
fn network_and_linux_paths() {
    assert_eq!(read(r"\\na"), Some((List::Computers, r"\\na".into())));
    assert_eq!(read(r"\\nas\ph"), Some((List::Shares("nas".into()), "ph".into())));
    assert_eq!(read("//nas/ph"), Some((List::Shares("nas".into()), "ph".into())));
    assert_eq!(read(r"\\nas\photos\20"), folders(r"\\nas\photos", "20"));
    // The systems of Linux are in the same list as the PCs.
    assert_eq!(read(r"\\wsl.localhost\Ub"), Some((List::Computers, r"\\wsl.localhost\ub".into())));
    assert_eq!(read(r"\\WSL$\Ubuntu\ho"), folders(r"\\WSL$\Ubuntu", "ho"));
    assert_eq!(read("/home/a/.con"), Some((List::Linux("/home/a/".into()), ".con".into())));
}

#[test]
fn values_replace_only_names_that_are_known() {
    let filled = |text| with_values(text, &variable);
    assert_eq!(filled(r"%HOME%\a"), r"D:\Home\a");
    assert_eq!(filled(r"C:\100%\x%y"), r"C:\100%\x%y");
    assert_eq!(filled("50%%home%"), r"50%D:\Home");
    assert_eq!(filled("%nothing%"), "%nothing%");
    assert_eq!(filled("%%"), "%%");
}

#[test]
fn a_terminal_is_named_by_its_name_alone() {
    assert_eq!(Terminal::named(" CMD "), Some(Terminal::CommandPrompt));
    assert_eq!(Terminal::named("wt.exe"), Some(Terminal::WindowsTerminal));
    assert_eq!(Terminal::named("PowerShell"), Some(Terminal::PowerShell));
    for text in ["cmd /c del", "cmd.txt", r"C:\cmd", "", "c md"] {
        assert_eq!(Terminal::named(text), None, "{text}");
    }
}
