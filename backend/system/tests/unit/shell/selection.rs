use std::{
    ffi::OsString,
    fs, process,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use windows::{
    Win32::{
        System::{Com::IServiceProvider, Variant::VARIANT},
        UI::Shell::{ILFindLastID, IShellView, SVSI_DESELECTOTHERS, SVSI_SELECT, SWFO_NEEDDISPATCH},
    },
    core::{GUID, Interface},
};

use super::*;

/// Does what Windows does for "Show in folder" once the folder is open. Asking Windows itself would open a window
/// of File Explorer if it did not find ours.
fn select(folder: &Path, names: &[&str]) -> Result<()> {
    let folder_list = Folder::new(folder)?;
    let (place, none) = (folder_list.value()?, VARIANT::default());
    // SAFETY: all values outlive the calls.
    unsafe {
        let list: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut window = 0;
        let found = list.FindWindowSW(&place, &none, SWC_BROWSER, &mut window, SWFO_NEEDDISPATCH)?;
        assert_ne!(window, 0);
        let services: IServiceProvider = found.cast()?;
        let view: IShellView = services.QueryService(&GUID::from_u128(1))?;
        for name in names {
            let item = Folder::new(&folder.join(name))?;
            view.SelectItem(ILFindLastID(item.0), (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0) as u32)?;
        }
    }
    Ok(())
}

#[test]
fn files_that_another_program_selects_arrive() {
    let folder = std::env::temp_dir().join(format!("foldlark selection {}", process::id()));
    fs::create_dir_all(&folder).unwrap();
    let names = ["a b.txt", "\u{e9}t\u{e9}.txt"];
    names.iter().for_each(|name| fs::write(folder.join(name), "").unwrap());
    let is_done = AtomicBool::new(false);
    let found = thread::scope(|scope| {
        let waiting = scope.spawn(|| {
            on_com_thread(|| {
                let (sender, items) = channel();
                // No window of ours is on the screen, so the desktop stands in for it.
                // SAFETY: takes nothing and only returns a window.
                let window = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() };
                let _listed = Listed::add(&folder, window, sender).unwrap();
                collect(&items, &|| is_done.load(Ordering::Relaxed))
            })
            .unwrap()
        });
        let end = Instant::now() + Duration::from_secs(10);
        let selected = loop {
            let selected = on_com_thread(|| select(&folder, &names)).unwrap();
            if selected.is_ok() || Instant::now() > end {
                break selected;
            }
            thread::sleep(STEP);
        };
        is_done.store(selected.is_err(), Ordering::Relaxed);
        selected.unwrap();
        waiting.join().unwrap()
    });
    let found: Vec<OsString> = found.iter().map(|path| path.file_name().unwrap().into()).collect();
    assert_eq!(found, names);
    // Off the list again.
    assert!(on_com_thread(|| select(&folder, &names)).unwrap().is_err());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn without_a_window_it_waits_only_until_the_end() {
    let start = Instant::now();
    assert!(wait_for_selection(&std::env::temp_dir(), Duration::from_millis(200), &|| false).is_empty());
    assert!(start.elapsed() < Duration::from_secs(5));
}
