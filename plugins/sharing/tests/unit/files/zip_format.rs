use super::*;

#[test]
fn large_files_use_the_longer_fields() {
    let file = |name: &str, size| Entry { path: PathBuf::new(), name: name.into(), size, changed: [0; 4] };
    let large = file("film.mkv", 5_000_000_000);
    assert_eq!(large.head().len(), 30 + 8 + 20);
    assert_eq!(large.tail(0).len(), 24);
    let after = file("after.txt", 1);
    // Only its place in the zip file is a large number.
    assert_eq!(after.listed(0, 5_000_000_100).len(), 46 + 9 + 4 + 8);
    assert_eq!(end(70_000, 0, 0).len(), 56 + 20 + 22);
}

#[test]
fn times_are_real_dates() {
    // 2026-12-28 at noon UTC. No time zone is a whole day away.
    let [_, _, a, b] = dos_time((1_798_459_200 + 11_644_473_600) * 10_000_000);
    let date = u16::from_le_bytes([a, b]);
    assert_eq!((date >> 9, date >> 5 & 15), (46, 12));
    assert_eq!(dos_time(0), [0, 0, 0x21, 0]);
}
