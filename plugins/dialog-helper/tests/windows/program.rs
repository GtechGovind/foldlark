//! The other program: shows one window of Windows and says what is in it.

use std::{cell::RefCell, path::Path};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
            Ole::IOleWindow,
            Registry::{HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, RegLoadAppKeyW, RegOverridePredefKey},
        },
        UI::{
            Shell::{
                FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog,
                IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{EnumChildWindows, GetClassNameW, GetDlgCtrlID, SendMessageW, SetTimer, WM_GETTEXT},
        },
    },
    core::{BOOL, HSTRING, Interface},
};

struct Shown {
    dialog: IFileDialog,
    window: bool,
    folder: String,
    name: String,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// Needs the kind of window and the folder for this test.
pub fn show(arguments: &[String]) {
    let [kind, root] = arguments else { panic!("{arguments:?}") };
    own_registry(Path::new(root));
    // SAFETY: this thread is new to COM, all texts outlive their calls, and the timer ends with the program.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let class = if kind == "save" { &FileSaveDialog } else { &FileOpenDialog };
        let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER).unwrap();
        let mut options = dialog.GetOptions().unwrap() | FOS_DONTADDTORECENT | FOS_FORCEFILESYSTEM;
        if kind == "folder" {
            options |= FOS_PICKFOLDERS;
        }
        dialog.SetOptions(options).unwrap();
        let start: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(Path::new(root).join("start").as_os_str()), None).unwrap();
        dialog.SetFolder(&start).unwrap();
        if kind == "save" {
            dialog.SetFileName(&HSTRING::from("my letter.txt")).unwrap();
        }
        let shown = Shown { dialog: dialog.clone(), window: false, folder: String::new(), name: String::new() };
        SHOWN.set(Some(shown));
        assert_ne!(SetTimer(None, 0, 50, Some(tick)), 0);
        // The test closes the window. Nothing else may.
        if dialog.Show(None).is_ok() {
            let chosen = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).unwrap();
            println!("chosen {}", chosen.to_string().unwrap());
        }
    }
}

/// Windows keeps the size and the folders of such windows for each user. Here it keeps them in a file of the test.
fn own_registry(root: &Path) {
    let file = HSTRING::from(root.join(format!("registry-{}", std::process::id())).as_os_str());
    let mut key = HKEY::default();
    // SAFETY: the text and the key outlive the calls. The key stays open for the life of the program.
    unsafe {
        RegLoadAppKeyW(&file, &raw mut key, KEY_ALL_ACCESS.0, 0, None).ok().unwrap();
        RegOverridePredefKey(HKEY_CURRENT_USER, Some(key)).ok().unwrap();
    }
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    SHOWN.with_borrow_mut(|shown| {
        let Some(shown) = shown else { return };
        // SAFETY: the window belongs to this thread, and the text of Windows is freed once.
        unsafe {
            if !shown.window {
                let window = shown.dialog.cast::<IOleWindow>().and_then(|dialog| dialog.GetWindow());
                let Ok(window) = window else { return };
                shown.window = true;
                println!("window {}", window.0 as isize);
            }
            if let Ok(text) = shown.dialog.GetFileName() {
                let name = text.to_string().unwrap();
                CoTaskMemFree(Some(text.0.cast()));
                if name != shown.name {
                    println!("name {name}");
                    shown.name = name;
                }
            }
            let folder = shown.dialog.GetFolder().and_then(|folder| folder.GetDisplayName(SIGDN_FILESYSPATH));
            if let Ok(text) = folder {
                let folder = text.to_string().unwrap();
                CoTaskMemFree(Some(text.0.cast()));
                if folder != shown.folder {
                    println!("folder {folder}");
                    shown.folder = folder;
                }
            }
        }
    });
}

fn class(window: HWND) -> String {
    let mut name = [0; 64];
    // SAFETY: the buffer says its own size.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length as usize])
}

/// What the field for the file name shows.
pub fn field_text(window: HWND) -> Option<String> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the address of the local below.
        unsafe {
            if GetDlgCtrlID(window) == 1001 && class(window) == "Edit" {
                *(found.0 as *mut HWND) = window;
            }
        }
        true.into()
    }
    let mut field = HWND::default();
    let mut text = [0u16; 260];
    // SAFETY: both locals outlive the calls, and the size is that of the buffer.
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(look), LPARAM((&raw mut field) as isize));
        let (size, to) = (WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize));
        let length = SendMessageW(field, WM_GETTEXT, Some(size), Some(to)).0;
        String::from_utf16(text.get(..usize::try_from(length).ok()?)?).ok()
    }
}
