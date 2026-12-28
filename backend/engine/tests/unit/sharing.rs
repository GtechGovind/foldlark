use super::*;

fn missing() -> Sharing {
    Sharing::with(Plugin::at(r"Z:\nowhere\undofold-sharing.exe".into(), Vec::new()))
}

fn all<T: Send + 'static>(job: io::Result<Running<T>>) -> Vec<T> {
    let job = job.unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

/// The other half, with the real program, is in `plugins/sharing/tests`.
#[test]
fn without_the_program_every_call_says_so_and_ends() {
    let gone = || "plugin_missing".to_owned();
    assert_eq!(all(missing().nearby(PathBuf::new(), true)), [Nearby::Limited(gone())]);
    assert_eq!(all(missing().send("x".into(), Vec::new())), [Step::Failed(gone())]);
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
