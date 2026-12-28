//! Links are made in a temporary folder. What they lead to must survive everything that is done to the link.

use super::{
    super::{
        Restore, Signals, Work, restore,
        tests::{Temp, done, run_all},
    },
    *,
};

/// Every kind that this PC and its user can make for `items`.
fn possible(temp: &Temp, items: &[ItemPath]) -> Vec<LinkKind> {
    let kinds = link_kinds(items, &temp.0, &temp.0);
    kinds.into_iter().filter(|(_, refused)| refused.is_none()).map(|(kind, _)| kind).collect()
}

fn reason(temp: &Temp, item: &Path, kind: LinkKind) -> Refused {
    link_kinds(&[item.into()], &temp.0, &temp.0).into_iter().find(|(one, _)| *one == kind).unwrap().1
}

/// Where a shortcut leads, as Windows reads it.
fn target_of(shortcut: &Path) -> PathBuf {
    let file = HSTRING::from(shortcut);
    let read = move || -> windows::core::Result<String> {
        let mut path = [0; MAX_PATH as usize];
        // SAFETY: COM is ready on this thread, and all texts live until the calls return.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&file, Default::default())?;
            link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
        }
        Ok(String::from_utf16_lossy(path.split(|unit| *unit == 0).next().unwrap()))
    };
    on_com_thread(read).unwrap().unwrap().into()
}

#[test]
fn every_kind_of_link_leads_to_the_content() {
    let temp = Temp::new();
    let (file, inner) = (temp.file("a.txt", "text"), temp.file("folder/b.txt", "inner"));
    let folder = inner.parent().unwrap().to_owned();
    let mut seen = Vec::new();
    for item in [&file, &folder] {
        for kind in possible(&temp, std::slice::from_ref(item)) {
            seen.push(kind);
            let at = temp.path(&format!("{kind:?}{}", if kind == LinkKind::Shortcut { ".lnk" } else { "" }));
            assert_eq!(link(item, &at, kind), Ok(at.clone()), "{kind:?}");
            if kind == LinkKind::Shortcut {
                assert_eq!(target_of(&at), *item);
            } else {
                let inside = if item == &folder { at.join("b.txt") } else { at.clone() };
                assert_eq!(fs::read(inside).unwrap(), if item == &folder { &b"inner"[..] } else { b"text" });
            }
            // A taken name is never replaced.
            let second = link(item, &at, kind).unwrap();
            assert_ne!(second, at);
            assert_eq!(
                run_all(Work::Delete(&[at.clone(), second.clone()])).iter().filter_map(|end| end.failed).count(),
                0
            );
            assert!(fs::symlink_metadata(&at).is_err() && fs::symlink_metadata(&second).is_err());
            assert_eq!((fs::read(&file).unwrap(), fs::read(&inner).unwrap()), (b"text".into(), b"inner".into()));
        }
    }
    for kind in [LinkKind::Shortcut, LinkKind::Junction, LinkKind::Hard] {
        assert!(seen.contains(&kind), "{kind:?}");
    }
    // Nothing half done is left.
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
}

#[test]
fn a_folder_link_goes_to_the_bin_and_back_without_its_content() {
    let temp = Temp::new();
    let inner = temp.file("folder/b.txt", "inner");
    let at = temp.path("link");
    link(inner.parent().unwrap(), &at, LinkKind::Junction).unwrap();
    let in_bin = run_all(Work::Recycle(std::slice::from_ref(&at))).remove(0).now_at.unwrap();
    assert!(fs::symlink_metadata(&at).is_err());
    assert_eq!(fs::read(&inner).unwrap(), b"inner");
    let signals = Signals { stopped: &|| false, paused: &|| false };
    let back = restore(&[Restore { in_bin, to: at.clone() }], signals, &mut |_| {}).unwrap();
    assert_eq!(back, [done(&at)]);
    assert_eq!(fs::read(at.join("b.txt")).unwrap(), b"inner");
    fs::remove_dir(&at).unwrap();
    assert_eq!(fs::read(&inner).unwrap(), b"inner");
}

#[test]
fn what_cannot_be_made_says_why() {
    let temp = Temp::new();
    let (file, folder) = (temp.file("a.txt", "text"), temp.0.clone());
    assert_eq!(reason(&temp, &file, LinkKind::Junction), Some("only_folders"));
    assert_eq!(reason(&temp, &folder, LinkKind::Hard), Some("only_files"));
    // A drive that is not there cannot do anything.
    let nowhere = link_kinds(&[file], Path::new(r"\\?\Volume{0}\"), &temp.0);
    let can: Vec<_> = nowhere.into_iter().filter(|(_, refused)| refused.is_none()).map(|(kind, _)| kind).collect();
    assert_eq!(can, [LinkKind::Shortcut]);
    // Trying left nothing behind.
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    assert!(link(&temp.path("missing.txt"), &temp.path("b.txt"), LinkKind::Hard).is_err());
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn a_path_that_a_shortcut_cannot_hold_is_refused() {
    let temp = Temp::new();
    let long = temp.path("longnames ".repeat(24).trim_end()).join("deep.txt");
    assert_eq!(link(&long, &temp.path("a.lnk"), LinkKind::Shortcut), Err(OperationError::PathTooLong));
}

#[test]
fn content_becomes_a_file_and_never_replaces_one() {
    let temp = Temp::new();
    let path = temp.path("Text.txt");
    assert_eq!(save(&path, b"one"), Ok(path.clone()));
    assert_eq!(save(&path, b"two"), Ok(temp.path("Text (2).txt")));
    assert_eq!((fs::read(&path).unwrap(), fs::read_dir(&temp.0).unwrap().count()), (b"one".into(), 2));
    assert!(save(&temp.path("gone/a.txt"), b"").is_err());
}
