use super::*;
use crate::{
    folders::test_folder::TestFolder,
    shell::registry::{Value, tests::TestKey},
};

#[test]
fn only_what_makes_a_file_is_listed() {
    let (key, folder) = (TestKey::new(), TestFolder::new());
    let file = folder.file("empty.docx");
    let set = |path: &str, name: &str, value: &str| key.0.write(path, name, Some(&Value::text(value))).unwrap();
    set(r".a7f3\ShellNew", "NullFile", "");
    set(r".b7f3\ShellNew", "Data", "x");
    set(".c7f3", "", "Word.7f3");
    set(r".c7f3\Word.7f3\ShellNew", "FileName", "empty.docx");
    set(r".d7f3\ShellNew", "FileName", "missing.docx");
    set(r".e7f3\ShellNew", "Command", "evil.exe");
    set(r".e7f3\ShellNew", "NullFile", "");
    set(r"NoEnding\ShellNew", "NullFile", "");
    let found = of_windows(&key.0, std::slice::from_ref(&folder.0));
    let found: Vec<_> = found.into_iter().map(|template| (template.ending, template.content)).collect();
    assert_eq!(
        found,
        [
            (".a7f3".into(), TemplateContent::Nothing),
            (".b7f3".into(), TemplateContent::Bytes(vec![b'x', 0, 0, 0])),
            (".c7f3".into(), TemplateContent::CopyOf(file)),
        ]
    );
}

#[test]
fn the_users_own_files_are_listed() {
    let folder = TestFolder::new();
    let letter = folder.file("Letter.txt");
    fs::create_dir(folder.0.join("folder")).unwrap();
    let own = own(&folder.0);
    let content = TemplateContent::CopyOf(letter);
    assert_eq!(own, [Template { name: "Letter".into(), ending: ".txt".into(), content, is_own: true }]);
}

#[test]
fn the_real_list_can_be_read() {
    let all = templates();
    assert!(all.iter().all(|template| !template.name.is_empty()));
    assert!(all.iter().all(|template| template.ending != ".lnk"), "making a shortcut starts a program");
}
