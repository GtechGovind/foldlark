use std::fs;

use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn checksums_are_the_known_ones() {
    let folder = TestFolder::new();
    let file = folder.0.join("a");
    fs::write(&file, "abc").unwrap();
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(checksum(&file, &|| false).unwrap(), abc);
    fs::write(&file, "").unwrap();
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(checksum(&file, &|| false).unwrap(), empty);
    // Longer than one part.
    fs::write(&file, vec![b'a'; 1_000_000]).unwrap();
    let million = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";
    assert_eq!(checksum(&file, &|| false).unwrap(), million);
    assert_eq!(checksum(&file, &|| true), Err(OperationError::Cancelled));
    assert_eq!(checksum(&folder.0.join("gone"), &|| false), Err(OperationError::NotFound));
}
