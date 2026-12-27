use super::*;

#[test]
fn records_are_split_and_broken_ones_do_not_crash() {
    let units = [4, 0, 8, 0, 0, 0, 65, 66];
    let all: Vec<_> = records(&units[..]).collect();
    assert_eq!(all.len(), 3, "the third record points far past the end");
    assert_eq!(name_at(all[2], 0, 400), "AB");
    assert_eq!(u64_at(all[2], 0), 65 | 66 << 16);
    assert_eq!(name_at(all[2], 90, 2), "");
}
