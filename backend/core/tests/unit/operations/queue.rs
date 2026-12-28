use std::path::Path;

use super::*;

fn claims(reads: &[&str], writes: &[&str], drives: &[&str]) -> Claims {
    let drives = drives.iter().map(|drive| drive.to_string()).collect();
    Claims::new(reads.iter().map(Path::new), writes.iter().map(Path::new), drives)
}

#[test]
fn jobs_on_the_same_file_or_folder_wait_for_each_other() {
    let copy = claims(&[r"C:\from\a", r"C:\from\b"], &[r"D:\to\a", r"D:\to\b"], &[]);
    for (reads, writes, shares) in [
        (vec![], vec![r"D:\TO\A"], true),
        (vec![], vec![r"\\?\D:\to\a\deep\x.txt"], true),
        (vec![], vec![r"D:\to"], true),
        (vec![r"D:\to\b\x"], vec![r"E:\x"], true),
        (vec![], vec![r"C:\from\b\x"], true),
        // Reading twice disturbs nobody.
        (vec![r"C:\from\a"], vec![r"E:\a"], false),
        (vec![], vec![r"D:\to\ab"], false),
        (vec![], vec![r"D:\to\c"], false),
        (vec![], vec![], false),
    ] {
        let other = claims(&reads, &writes, &[]);
        assert_eq!(copy.share_files(&other), shares, "{reads:?} {writes:?}");
        assert_eq!(other.share_files(&copy), shares, "{writes:?} {reads:?}");
    }
}

#[test]
fn an_undo_runs_alone() {
    assert!(Claims::everything().share_files(&Claims::default()));
    assert!(Claims::default().share_files(&Claims::everything()));
}

#[test]
fn only_a_slow_drive_is_shared_one_by_one() {
    let (one, other) = (claims(&[], &[r"E:\a"], &["e"]), claims(&[], &[r"E:\b"], &["c", "e"]));
    assert!(one.share_drive(&other));
    assert!(!one.share_drive(&claims(&[], &[r"C:\b"], &[])));
}
