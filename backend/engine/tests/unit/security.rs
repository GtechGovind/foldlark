use super::*;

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
