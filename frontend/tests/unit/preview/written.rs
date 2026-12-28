use super::*;

#[test]
fn only_names_beside_the_file_are_followed() {
    let folder = Path::new(r"C:\docs\guide");
    let to = |name| beside(folder, name).map(|path| path.to_string_lossy().into_owned());
    assert_eq!(to("a.png").as_deref(), Some(r"C:\docs\guide\a.png"));
    assert_eq!(to("./img/a%20b.png#x").as_deref(), Some(r"C:\docs\guide\img\a b.png"));
    assert_eq!(to("../a.md?raw=1").as_deref(), Some(r"C:\docs\a.md"));
    for name in [
        "https://example.com/a.png",
        "//server/share/a.png",
        r"\\server\share\a.png",
        "%5C%5Cserver/a.png",
        "file:///C:/a.png",
        "C:/a.png",
        "%43:/a.png",
        "/a.png",
        "a.png:hidden",
        "",
        "data:image/png;base64,AA",
        "../../../a.png",
    ] {
        assert_eq!(to(name), None, "{name}");
    }
}

#[test]
fn only_harmless_links_leave_the_app() {
    assert!(is_page("https://example.com") && is_page("HTTP://example.com") && is_page("mailto:a@example.com"));
    assert!(!is_page("ms-settings:") && !is_page("file:///C:/a.exe") && !is_page("a.exe"));
}

#[test]
fn headings_are_found_by_their_name() {
    let text = "# One\n\n```\n# not this\n```\n\n## Two words, here!\n";
    assert_eq!(heading(text, "one"), Some(2));
    assert_eq!(heading(text, "two-words-here"), text.find("Two"));
    assert_eq!(heading(text, "not-this"), None);
}

#[test]
fn remote_pictures_are_refused_at_once() {
    let pictures = Pictures::default();
    pictures.source("https://example.com/a.png");
    pictures.source("a.png");
    let all = pictures.lock();
    assert!(matches!(all["https://example.com/a.png"], Loaded::Never));
    assert!(matches!(all["a.png"], Loaded::Waits));
}

#[gpui::test]
fn a_page_with_pictures_loads_only_its_own(cx: &mut gpui::TestAppContext) {
    use crate::preview::{
        content::Content,
        tests::{TestFolder, open_window, show, wait},
    };
    let folder = TestFolder::new();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10"/></svg>"#;
    folder.file("own.svg", svg);
    let text = "# Title\n\n![own](own.svg)\n\n![far](https://example.com/a.png)\n\n<img src=\"//server/share/b.png\">\n\n- one\n";
    let path = folder.file("a.md", text);
    let (preview, commands, cx) = open_window(&folder, cx);
    show(&preview, &path, cx);
    let view = |preview: &crate::preview::Preview| match &preview.shown.as_ref()?.content {
        Content::Written(view) => Some(view.clone()),
        _ => None,
    };
    wait(&preview, cx, |preview, cx| {
        let Some(view) = view(preview) else { return false };
        let pictures = view.read(cx).pictures.lock();
        let is = |name: &str, test: fn(&Loaded) -> bool| pictures.get(name).is_some_and(test);
        is("own.svg", |own| matches!(own, Loaded::Here(_)))
            && is("https://example.com/a.png", |far| matches!(far, Loaded::Never))
            && is("//server/share/b.png", |far| matches!(far, Loaded::Never))
    });
    // A link to another file shows that one.
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    view.update_in(cx, |view, window, cx| {
        view.follow("own.svg", window, cx);
        view.follow("file:///C:/Windows/notepad.exe", window, cx);
        view.follow("#title", window, cx);
    });
    cx.run_until_parked();
    let commands = commands.borrow();
    let [Command::Preview(own), Command::Tell("preview.no_link")] = commands.as_slice() else { panic!() };
    assert!(own.ends_with("own.svg"));
}
