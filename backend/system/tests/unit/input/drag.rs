use super::*;
use crate::{folders::test_folder::TestFolder, input::formats::read_file_list};
use windows::{Win32::UI::Shell::CFSTR_SHELLIDLIST, core::w};

/// The paths another app would read from the object.
fn paths_in(object: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: as in `read_said`.
    unsafe {
        let mut medium = object.GetData(&in_memory(CF_HDROP.0)).unwrap();
        let files = read_file_list(medium.u.hGlobal);
        ReleaseStgMedium(&mut medium);
        files
    }
}

fn has(object: &IDataObject, name: PCWSTR) -> bool {
    // SAFETY: the object and the format live through the call.
    unsafe { object.QueryGetData(&in_memory(format_number(name).unwrap())) }.is_ok()
}

/// What another app does after a drop.
fn say(object: &IDataObject, name: PCWSTR, effect: DROPEFFECT) {
    let memory = shared_memory(&effect.0.to_le_bytes()).unwrap();
    let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: *memory }, ..Default::default() };
    // SAFETY: the object takes over the memory.
    unsafe { object.SetData(&in_memory(format_number(name).unwrap()), &medium, true) }.unwrap();
    std::mem::forget(memory);
}

#[test]
fn real_files_get_paths_and_the_shells_own_format() {
    let folder = TestFolder::new();
    let inner = folder.0.join("inner");
    std::fs::create_dir(&inner).unwrap();
    // Items from two folders, as search results are.
    let files = [folder.file("one.txt"), inner.clone(), inner.join("two.txt")];
    std::fs::write(&files[2], "").unwrap();
    on_com_thread(|| {
        let object = data_object(&files).unwrap();
        let names =
            |files: &[PathBuf]| files.iter().map(|file| file.file_name().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(names(&paths_in(&object)), names(&files));
        assert!(has(&object, CFSTR_SHELLIDLIST));
    })
    .unwrap();
}

#[test]
fn files_that_cannot_be_looked_up_still_give_their_paths() {
    on_com_thread(|| {
        let missing = [PathBuf::from(r"C:\no-such-folder-7f3a\a.txt")];
        let object = data_object(&missing).unwrap();
        assert_eq!(paths_in(&object), missing);
        assert!(data_object(&[PathBuf::from(r"C:\no-such-folder-7f3a\odd.")]).is_err());
        let many: Vec<_> = (0..2_000).map(|n| PathBuf::from(format!(r"C:\no-such-7f3a\{n}"))).collect();
        assert_eq!(paths_in(&data_object(&many).unwrap()), many);
    })
    .unwrap();
}

#[test]
fn the_other_apps_answer_can_be_read_from_both_kinds_of_object() {
    let folder = TestFolder::new();
    let real = folder.file("one.txt");
    on_com_thread(|| {
        for file in [real.clone(), PathBuf::from(r"C:\no-such-7f3a.txt")] {
            let object = data_object(&[file]).unwrap();
            assert_eq!(read_said(&object, CFSTR_PERFORMEDDROPEFFECT), None);
            say(&object, CFSTR_PERFORMEDDROPEFFECT, DROPEFFECT_MOVE);
            assert_eq!(read_said(&object, CFSTR_PERFORMEDDROPEFFECT), Some(DROPEFFECT_MOVE));
            assert_eq!(read_said(&object, w!("Logical Performed DropEffect")), None);
        }
    })
    .unwrap();
}

#[test]
fn originals_are_only_given_up_when_the_other_app_says_so_twice() {
    let (none, moved) = (DROPEFFECT(0), DROPEFFECT_MOVE);
    assert_eq!(meaning(moved, Some(moved), None), Dragged::WantsMove);
    assert_eq!(meaning(moved, None, None), Dragged::Copied);
    assert_eq!(meaning(moved, Some(none), None), Dragged::Copied);
    // File Explorer moved the files itself.
    assert_eq!(meaning(none, Some(none), Some(moved)), Dragged::Copied);
    assert_eq!(meaning(DROPEFFECT_COPY, Some(DROPEFFECT_COPY), None), Dragged::Copied);
    assert_eq!(meaning(DROPEFFECT_LINK, None, None), Dragged::Linked);
    assert_eq!(meaning(none, None, None), Dragged::Nothing);
}

#[test]
fn dragging_nothing_starts_no_drag() {
    assert_eq!(drag_out(&[]), Dragged::Nothing);
}
