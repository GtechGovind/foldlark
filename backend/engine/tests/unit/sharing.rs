use super::*;

fn missing() -> Sharing {
    // Nothing is written there.
    with(&crate::Shared::new("Z:/nowhere".as_ref()))
}

fn with(shared: &crate::Shared) -> Sharing {
    let plugin = Plugin::at(r"Z:\nowhere\undofold-sharing.exe".into(), Vec::new());
    Sharing::with(plugin, &SettingsStore::new(shared))
}

fn all<T: Send + 'static>(job: io::Result<Running<T>>) -> Vec<T> {
    let job = job.unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

/// The other half, with the real program, is in `plugins/sharing/tests`.
#[test]
fn without_the_program_every_call_says_so_and_ends() {
    let device = Device { id: "x".into(), name: String::new(), kind: Kind::Phone, known: None };
    let gone = || "plugin_missing".to_owned();
    assert_eq!(all(missing().nearby(PathBuf::new(), true)), [Nearby::Limited(gone())]);
    assert_eq!(all(missing().send(device, Vec::new())), [Step::Failed(gone())]);
    assert_eq!(all(missing().page(Vec::new(), PathBuf::new())), [Nearby::Limited(gone())]);
    assert_eq!(all(missing().answer(1, true)), [gone()]);
}

#[test]
fn codes_from_outside_never_reach_the_log() {
    assert_eq!(fixed("refused"), "refused");
    assert_eq!(fixed("C:\\Users\\me"), "plugin_failed");
    assert_eq!(reason(&PluginError::Failed("refused".into())), "refused");
}

#[test]
fn windows_says_what_is_wrong_with_a_file() {
    let gone = std::env::temp_dir().join("sharing-gone.txt");
    let ready = all(missing().for_windows(vec![gone], "x".into()));
    assert!(matches!(ready[..], [Err("not_found")]));
    assert_eq!(all(missing().windows_receiving()).len(), 1);
}

#[test]
fn devices_are_remembered_with_their_key_and_forgotten() {
    let folder = crate::free_folder::free_folder("known-devices");
    let sharing = with(&crate::Shared::new(&folder));
    // Names of this test only, because Windows' store is that of the user.
    let made = |number: usize| Known {
        id: format!("test-{}-{number}", std::process::id()),
        key: Key(format!("key {number}")),
    };
    let names = |sharing: &Sharing| {
        let devices = sharing.settings.read(|settings| settings.known_devices.clone());
        devices.into_iter().map(|device| device.name).collect::<Vec<_>>()
    };
    let remember = |number: usize, name: &str| assert!(all(sharing.remember(made(number), name.into())).is_empty());
    remember(0, "Desk");
    remember(1, "Laptop");
    assert_eq!(sharing.known().unwrap(), [made(0), made(1)]);
    let is_trusted = sharing.settings.read(|settings| settings.known_devices.iter().any(|one| one.is_trusted));
    assert!(!is_trusted, "that is for the user to say");
    // The same PC after it forgot us.
    remember(2, "Desk");
    assert_eq!(
        (names(&sharing), sharing.known().unwrap()),
        (vec!["Laptop".into(), "Desk".into()], vec![made(1), made(2)])
    );
    assert!(all(sharing.forget(&made(1).id)).is_empty());
    assert_eq!(sharing.known().unwrap(), [made(2)]);
    // Another start of the app, and too many.
    let sharing = with(&crate::Shared::new(&folder));
    assert_eq!(sharing.known().unwrap(), [made(2)]);
    for number in 3..3 + MOST_KNOWN {
        assert!(all(sharing.remember(made(number), number.to_string())).is_empty());
    }
    assert_eq!((names(&sharing).len(), sharing.known().unwrap()[0].clone()), (MOST_KNOWN, made(3)));
    for number in 0..3 + MOST_KNOWN {
        all(sharing.forget(&made(number).id));
    }
    assert!(sharing.known().unwrap().is_empty() && sharing.forgetful().known().is_none());
}
