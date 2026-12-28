use std::fs;

use super::*;
use crate::folders::test_folder::TestFolder;

fn make(path: &Path, target: &Path) {
    let (path, target) = (shell_path(path).unwrap(), shell_path(target).unwrap());
    on_com_thread(|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(target.as_path())).unwrap();
        link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(path.as_path()), true).unwrap();
    })
    .unwrap();
}

#[test]
fn every_part_of_a_shortcut_can_change() {
    let folder = TestFolder::new();
    let (link, target) = (folder.0.join("to.lnk"), folder.file("target.txt"));
    make(&link, &target);
    let read = |part| read_shortcut(&link, part).unwrap();
    assert!(read(ShortcutPart::Target).unwrap().ends_with("target.txt"));
    assert_eq!(read(ShortcutPart::Arguments), None);
    for (part, text) in [
        (ShortcutPart::Target, r"C:\Windows\notepad.exe"),
        (ShortcutPart::Arguments, r#"/a "b c" ü"#),
        (ShortcutPart::Folder, r"%TEMP%"),
        (ShortcutPart::Comment, "What it is for"),
    ] {
        write_shortcut(&link, part, Some(text)).unwrap();
        assert_eq!(read(part).as_deref(), Some(text));
    }
    write_shortcut(&link, ShortcutPart::Arguments, None).unwrap();
    assert_eq!(read(ShortcutPart::Arguments), None);
    assert_eq!(write_shortcut(&link, ShortcutPart::Target, None), Err(OperationError::NotKept));
    assert_eq!(read(ShortcutPart::Comment).as_deref(), Some("What it is for"));
}

#[test]
fn a_file_that_is_no_shortcut_stays_as_it_is() {
    let folder = TestFolder::new();
    let file = folder.file("not.lnk");
    assert!(read_shortcut(&file, ShortcutPart::Target).is_err());
    assert!(write_shortcut(&file, ShortcutPart::Target, Some("x")).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "test");
}
