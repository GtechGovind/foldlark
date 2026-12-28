use super::*;

#[test]
fn anything_unknown_counts_as_off() {
    let known = [None, Some(0), Some(1), Some(2), Some(9)].map(meaning);
    assert_eq!(known, [Receiving::Off, Receiving::Off, Receiving::OwnDevices, Receiving::Everyone, Receiving::Off]);
    // Only reads, whatever this PC says.
    receiving();
}
