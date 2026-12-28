use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::Interface,
};

use super::*;
use crate::folders::test_folder::TestFolder;

/// Makes a shortcut the way Windows does for its recent list.
fn shortcut(at: &Path, to: &Path) {
    use_com();
    // SAFETY: the texts outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(to)).unwrap();
        link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(at), true).unwrap();
    }
}

#[test]
fn recent_items_have_their_real_place_kind_and_time() {
    let folder = TestFolder::new();
    // Shortcuts hold the plain form of a path, with every name in full.
    let full = fs::canonicalize(&folder.0).unwrap();
    let plain = PathBuf::from(full.to_str().unwrap().trim_start_matches(r"\\?\"));
    fs::create_dir(folder.0.join("inside")).unwrap();
    folder.file("report.txt");
    shortcut(&plain.join("a.lnk"), &plain.join("report.txt"));
    shortcut(&plain.join("b.lnk"), &plain.join("inside"));
    folder.file("broken.lnk");
    let long_ago = SystemTime::now() - Duration::from_secs(90_000);
    fs::File::options().write(true).open(plain.join("a.lnk")).unwrap().set_modified(long_ago).unwrap();

    let items = read_shortcuts(&plain, &|| false).unwrap();
    let found: Vec<_> = items.iter().map(|item| (item.path.clone(), item.kind)).collect();
    assert_eq!(found, [(plain.join("inside"), ItemKind::Folder), (plain.join("report.txt"), ItemKind::File)]);
    assert!(items[1].opened.duration_since(long_ago).is_ok_and(|off| off < Duration::from_secs(1)));
    assert_eq!(read_shortcuts(&plain, &|| true).unwrap(), []);
}

#[test]
fn windows_lists_can_be_read() {
    // Only numbers, because the names are the user's own.
    assert!(recent_items(&|| false).is_ok_and(|items| items.len() <= MOST_ITEMS));
    assert!(last_starts().values().all(|time| *time > UNIX_EPOCH));
}

#[test]
fn a_large_value_does_not_end_the_list_of_app_starts() {
    use windows::Win32::System::Registry::RegQueryInfoKeyW;
    for list in START_LISTS {
        let place = format!(r"{START_PLACE}\{list}\Count");
        let mut key = HKEY::default();
        let mut count = 0;
        // SAFETY: the text and the number outlive the calls, and the key is closed after its last use.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(&place), None, KEY_READ, &mut key) != ERROR_SUCCESS {
                continue;
            }
            let count = Some(&raw mut count);
            let _ = RegQueryInfoKeyW(key, None, None, None, None, None, None, count, None, None, None, None);
            let _ = RegCloseKey(key);
        }
        // Windows has one large value in each list. One more may appear while we count.
        assert!(registry_values(&place).len() + 2 >= count as usize);
    }
}

#[test]
fn app_names_and_times_are_read_from_windows_form() {
    assert_eq!(turn_letters("Zvpebfbsg.Jbeq_8!N"), "Microsoft.Word_8!A");
    let mut data = vec![0; 72];
    assert_eq!(start_time(&data), None);
    data[60..68].copy_from_slice(&((SECONDS_TO_1970 + 2) * STEPS_PER_SECOND).to_le_bytes());
    assert_eq!(start_time(&data), Some(UNIX_EPOCH + Duration::from_secs(2)));
    assert_eq!(start_time(&data[..30]), None);
}

#[test]
fn today_started_less_than_a_day_ago() {
    let ago = SystemTime::now().duration_since(start_of_today()).unwrap();
    assert!(ago < Duration::from_secs(25 * 60 * 60));
}

#[test]
fn a_look_tells_gone_from_unreachable() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    assert!(matches!(look(&file), Look::There { kind: ItemKind::File, modified: Some(_) }));
    assert!(matches!(look(&folder.0), Look::There { kind: ItemKind::Folder, .. }));
    assert_eq!(look(&folder.0.join("no").join("such.txt")), Look::Gone);
    let free = (b'D'..=b'Z').find(|letter| !has_letter(*letter)).unwrap();
    assert_eq!(look(Path::new(&format!(r"{}:\a.txt", char::from(free)))), Look::Unreachable);
}

#[test]
fn a_dead_network_folder_is_not_waited_for() {
    // A name that cannot exist, so nothing on the network is asked for a real one.
    let path = Path::new(r"\\no-such-server.invalid\share\a.txt");
    assert!(is_on_network(path));
    assert!(!is_on_network(&std::env::temp_dir()));
    let started = Instant::now();
    for _ in 0..10 {
        assert!(!matches!(look(path), Look::There { .. }));
    }
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_shortcut_says_where_it_leads_also_when_that_is_gone() {
    let test = TestFolder::new();
    let plain = PathBuf::from(test.0.to_str().unwrap().trim_start_matches(r"\\?\"));
    let (folder, link) = (plain.join("target"), plain.join("to it.lnk"));
    fs::create_dir(&folder).unwrap();
    shortcut(&link, &folder);
    assert!(crate::folders::link_target(&link).unwrap().ends_with("target"));
    fs::remove_dir(&folder).unwrap();
    assert!(crate::folders::link_target(&link).unwrap().ends_with("target"));
}
