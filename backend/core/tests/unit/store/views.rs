use super::*;
use crate::settings::ViewAs;

fn folder(path: &str) -> Place {
    Place::Folder(path.into())
}

#[test]
fn a_folder_keeps_its_view_however_its_path_is_written() {
    let store = Store::in_memory().unwrap();
    let view = |icon_size| View { view_as: ViewAs::Icons, icon_size, ..View::default() };
    store.save_view(&folder(r"D:\Photos\Été"), &view(100)).unwrap();
    assert_eq!(store.view(&folder(r"\\?\d:\photos\ÉTÉ\")).unwrap(), Some(view(100)));
    assert_eq!(store.view(&folder(r"D:\Photos")).unwrap(), None);
    store.save_view(&folder(r"d:\photos\été"), &view(64)).unwrap();
    assert_eq!(store.view(&folder(r"D:\Photos\Été")).unwrap(), Some(view(64)));
    assert_eq!(store.view(&Place::RecycleBin).unwrap(), None);
    store.save_view(&Place::RecycleBin, &view(48)).unwrap();
    assert_eq!(store.view(&Place::RecycleBin).unwrap(), Some(view(48)));
    store.forget_view(&folder(r"D:\Photos\Été")).unwrap();
    assert_eq!(store.view(&folder(r"D:\Photos\Été")).unwrap(), None);
}

#[test]
fn the_oldest_views_make_room() {
    let store = Store::in_memory().unwrap();
    store
        .write(|change| {
            let mut add = change.prepare("INSERT INTO folder_views (folder, view) VALUES (?1, '{}')")?;
            (0..MOST).try_for_each(|number| add.execute([format!("C:\\{number}")]).map(drop))
        })
        .unwrap();
    // Changed again, so it is not the oldest any more.
    store.save_view(&folder(r"C:\0"), &View::default()).unwrap();
    store.save_view(&folder(r"C:\new"), &View::default()).unwrap();
    let has = |path: &str| store.view(&folder(path)).unwrap().is_some();
    assert_eq!([r"C:\0", r"C:\1", r"C:\2", r"C:\new"].map(has), [true, false, true, true]);
}
