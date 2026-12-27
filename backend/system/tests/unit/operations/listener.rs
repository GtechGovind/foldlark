use super::*;

#[test]
fn only_the_recycle_flag_counts_as_going_to_the_bin() {
    assert!(goes_to_bin(0x80));
    assert!(goes_to_bin(0x8A));
    assert!(!goes_to_bin(0));
    assert!(!goes_to_bin(!0x80));
}
