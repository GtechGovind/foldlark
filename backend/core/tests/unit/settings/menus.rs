use super::*;

fn parts(texts: &[&str]) -> Vec<Vec<String>> {
    texts.iter().map(|text| text.split_whitespace().map(Into::into).collect()).collect()
}

fn shifted(shown: &[&str], id: &str, is_down: bool) -> Vec<Vec<String>> {
    let mut menu = MenuEdit::default();
    menu.shift(parts(shown), id, is_down);
    menu.parts
}

#[test]
fn entries_move_inside_a_part_and_over_its_edge() {
    let shown = ["cut copy", "open view", "print"];
    assert_eq!(shifted(&shown, "view", false), parts(&["cut copy", "view open", "print"]));
    assert_eq!(shifted(&shown, "view", true), parts(&["cut copy", "open", "view print"]));
    assert_eq!(shifted(&shown, "print", false), parts(&["cut copy", "open view print"]));
    assert_eq!(shifted(&shown, "cut", true), parts(&["copy cut", "open view", "print"]));
    // Buttons stay buttons, and rows stay rows.
    assert_eq!(shifted(&shown, "copy", true), parts(&shown));
    assert_eq!(shifted(&shown, "open", false), parts(&shown));
    assert_eq!(shifted(&["", "open view"], "view", false), parts(&["", "view open"]));
    for (id, is_down, can) in
        [("copy", true, false), ("open", false, false), ("print", true, false), ("print", false, true)]
    {
        assert_eq!(can_shift(&parts(&shown), id, is_down), can, "{id}");
    }
}

#[test]
fn pinned_entries_move_among_themselves() {
    let mut menu = MenuEdit::default();
    menu.pin("a", true);
    menu.pin("b", true);
    menu.shift(parts(&["", "c"]), "b", false);
    assert_eq!(menu.pinned, ["b", "a"]);
    menu.shift(parts(&["", "c"]), "b", false);
    assert_eq!(menu.pinned, ["b", "a"]);
    assert!(menu.parts.is_empty());
    menu.pin("b", false);
    assert!(!menu.is_pinned("b") && menu.is_pinned("a"));
}

#[test]
fn each_kind_has_its_own_changes_and_empty_ones_are_forgotten() {
    let mut settings = Settings::default();
    let mut menu = settings.menu(".txt");
    menu.show("open", false);
    menu.rename("print", "  On paper ");
    settings.set_menu(menu.clone());
    assert!(settings.menu(".txt").is_hidden("open") && !settings.menu(".png").is_hidden("open"));
    assert_eq!(settings.menu(".txt").names["print"], "On paper");
    let text = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
    menu.show("open", true);
    menu.rename("print", " ");
    settings.set_menu(menu);
    assert_eq!(settings, Settings::default());
}

#[test]
fn an_entry_is_kept_on_a_level_only_when_the_app_has_it_on_the_other() {
    let mut menu = MenuEdit::default();
    menu.raise("checksums", true, false);
    menu.raise("open", false, true);
    assert_eq!((&menu.first[..], &menu.more[..]), (&["checksums".to_owned()][..], &["open".to_owned()][..]));
    menu.pin("checksums", true);
    menu.raise("checksums", false, false);
    menu.raise("open", true, true);
    assert_eq!(menu, MenuEdit::default());
}
