use super::*;
use crate::items::ItemKind;

fn path(path: &str) -> ViewRule {
    ViewRule { applies: Applies::Path(path.into()), view: View { icon_size: path.len() as u16, ..View::default() } }
}

fn found(folder: &str, content: Option<Kind>, rules: &[ViewRule]) -> Option<Applies> {
    rule_for(Path::new(folder), content, rules).map(|rule| rule.applies.clone())
}

#[test]
fn the_more_exact_path_wins_in_any_order() {
    let content = ViewRule { applies: Applies::Content(Kind::Image), view: View::default() };
    let mut rules = vec![path(r"D:\Photos"), path(r"d:\photos\2026\"), path(r"D:\"), content];
    for _ in 0..rules.len() {
        rules.rotate_left(1);
        let photos = Some(Kind::Image);
        assert_eq!(found(r"D:\Photos\2026\May", photos, &rules), Some(Applies::Path(r"d:\photos\2026\".into())));
        assert_eq!(found(r"D:\PHOTOS\2025", photos, &rules), Some(Applies::Path(r"D:\Photos".into())));
        // Only the start of a name is another folder.
        assert_eq!(found(r"D:\Photos of 2026", None, &rules), Some(Applies::Path(r"D:\".into())));
        assert_eq!(found(r"C:\Photos", photos, &rules), Some(Applies::Content(Kind::Image)));
        assert_eq!(found(r"C:\Photos", Some(Kind::Video), &rules), None);
    }
    assert_eq!(found(r"C:\Photos", None, &[path("")]), None);
}

#[test]
fn a_new_rule_replaces_the_one_for_the_same_folders() {
    let mut settings = Settings::default();
    settings.set_view_rule(path(r"D:\Photos"));
    settings.set_view_rule(path(r"D:\Music"));
    settings.set_view_rule(path(r"d:\PHOTOS\"));
    assert_eq!(settings.view_rules.iter().map(|rule| rule.view.icon_size).collect::<Vec<_>>(), [8, 10]);
    settings.forget_view_rule(&Applies::Path(r"D:\photos".into()));
    assert_eq!(settings.view_rules, [path(r"D:\Music")]);
}

#[test]
fn rules_can_be_written_by_hand() {
    let text = r#"{ "view_rules": [
        { "path": "D:\\Photos", "view": { "view_as": "icons", "then": { "by": "size", "descending": true } } },
        { "content": "image", "view": {} }
    ] }"#;
    let settings: Settings = serde_json::from_str(text).unwrap();
    let [first, second] = &settings.view_rules[..] else { panic!("both rules") };
    assert_eq!(first.applies, Applies::Path(r"D:\Photos".into()));
    assert_eq!((first.view.view_as, first.view.then.unwrap().by), (ViewAs::Icons, SortBy::Size));
    assert_eq!((&second.applies, &second.view), (&Applies::Content(Kind::Image), &View::default()));
    let again: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
    assert_eq!(again, settings);
}

#[test]
fn a_folder_is_known_by_what_most_files_are() {
    let folder = |names: &[&str]| -> Vec<Item> {
        let item = |name: &&str| Item {
            name: (*name).into(),
            kind: if name.contains('.') { ItemKind::File } else { ItemKind::Folder },
            size: 1,
            modified: None,
            hidden: name.starts_with('.'),
            system: false,
            cloud_only: false,
        };
        names.iter().map(item).collect()
    };
    let photos = ["a.jpg", "b.PNG", "c.heic", "notes.txt", "one", "two", "three", ".x.db", ".y.db"];
    assert_eq!(main_kind(&folder(&photos)), Some(Kind::Image));
    assert_eq!(main_kind(&folder(&["a.jpg", "b.jpg"])), None, "too few to say");
    assert_eq!(main_kind(&folder(&["a.jpg", "b.jpg", "c.jpg", "d.txt", "e.txt"])), None);
    assert_eq!(main_kind(&folder(&["a.xyz", "b.xyz", "c.xyz"])), None);
    assert_eq!(main_kind(&[]), None);
}
