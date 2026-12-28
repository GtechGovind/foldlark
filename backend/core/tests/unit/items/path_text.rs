use super::*;

fn text(path: &str, style: PathStyle) -> Option<String> {
    path_text(Path::new(path), style, Path::new(r"C:\work\site"))
}

#[test]
fn a_path_is_written_the_way_each_program_wants_it() {
    let path = r"C:\work\My #1 é.txt";
    let cases = [
        (PathStyle::Full, path),
        (PathStyle::Quoted, r#""C:\work\My #1 é.txt""#),
        (PathStyle::Relative, r"..\My #1 é.txt"),
        (PathStyle::Linux, "/mnt/c/work/My #1 é.txt"),
        (PathStyle::Web, "file:///C:/work/My%20%231%20%C3%A9.txt"),
        (PathStyle::Name, "My #1 é.txt"),
    ];
    for (style, wanted) in cases {
        assert_eq!(text(path, style).as_deref(), Some(wanted), "{style:?}");
    }
}

#[test]
fn places_on_the_network_and_whole_drives_work_too() {
    let share = r"\\server\my share\a b";
    assert_eq!(text(share, PathStyle::Network).as_deref(), Some(share));
    assert_eq!(text(share, PathStyle::Web).as_deref(), Some("file://server/my%20share/a%20b"));
    let linux = r"\\wsl.localhost\Ubuntu\home\me";
    assert_eq!(text(linux, PathStyle::Linux).as_deref(), Some("/home/me"));
    assert_eq!(text(r"\\wsl$\Ubuntu\", PathStyle::Linux).as_deref(), Some("/"));
    assert_eq!(text(r"D:\", PathStyle::Linux).as_deref(), Some("/mnt/d"));
    assert_eq!(text(r"D:\", PathStyle::Web).as_deref(), Some("file:///D:/"));
    assert_eq!(text(r"D:\", PathStyle::Name).as_deref(), Some(r"D:\"));
}

#[test]
fn a_path_that_does_not_exist_in_a_style_is_not_made_up() {
    assert_eq!(text(r"C:\a", PathStyle::Network), None);
    assert_eq!(text(r"D:\a", PathStyle::Relative), None);
    assert_eq!(text(r"\\server\share\a", PathStyle::Linux), None);
}

#[test]
fn a_relative_path_goes_up_and_down_and_ignores_capitals() {
    for (path, wanted) in
        [(r"c:\WORK\Site\In\a", r"In\a"), (r"C:\work\site", "."), (r"C:\work", ".."), (r"C:\other\a", r"..\..\other\a")]
    {
        assert_eq!(text(path, PathStyle::Relative).as_deref(), Some(wanted), "{path}");
    }
}
