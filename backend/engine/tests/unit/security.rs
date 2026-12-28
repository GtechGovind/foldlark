use std::fs;

use super::*;

#[test]
fn a_program_of_windows_is_trusted_and_belongs_to_windows() {
    let read = Security.read(r"C:\Windows\explorer.exe".into()).unwrap();
    let trust = read.next_blocking().unwrap().unwrap();
    assert!(matches!(trust.signature, Some(Signature::Valid { .. })));
    assert_eq!(trust.access.mine, Level::Read);
    assert!(read.next_blocking().is_none());
}

#[test]
fn a_text_has_no_signature_and_a_missing_file_a_reason() {
    let folder = crate::free_folder::free_folder("security");
    let file = folder.join("a.txt");
    fs::write(&file, "text").unwrap();
    let trust = Security.read(file.clone()).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(trust.signature, None);
    assert!(trust.access.mine >= Level::Change);
    fs::remove_file(&file).unwrap();
    assert_eq!(Security.read(file).unwrap().next_blocking().unwrap(), Err("not_found"));
}

#[test]
fn a_scan_ends_once_and_tells_what_it_could_not_look_at() {
    let gone = std::env::temp_dir().join("no such file 8c1f");
    let job = Security.scan(vec![gone.clone()]).unwrap();
    let first = job.next_blocking().unwrap();
    if first == Scan::Failed("no_antivirus") {
        return;
    }
    assert_eq!(first, Scan::Unknown(gone, "not_found"));
    assert_eq!(job.next_blocking(), Some(Scan::Done));
    assert!(job.next_blocking().is_none());
}
