use super::*;

#[test]
fn the_salt_is_the_published_one() {
    assert_eq!(SALT, sha256(b"D2D").unwrap());
}

#[test]
fn only_the_next_message_of_the_other_side_opens() {
    let next = [5; 32];
    let mut out = Seal::new(&next, Side::Client).unwrap();
    let mut open = Seal::new(&next, Side::Client).unwrap();
    let (one, two) = (out.close(b"one").unwrap(), out.close(&[7; 100_000]).unwrap());
    assert_eq!(open.open(&two), Err("damaged"), "one was left out");
    assert_eq!(open.open(&one).unwrap(), b"one");
    assert_eq!(open.open(&one), Err("damaged"), "it comes a second time");
    // Our own message, sent back to us.
    assert!(Seal::new(&next, Side::Server).unwrap().open(&one).is_err());
    for at in (0..two.len()).step_by(997) {
        let mut changed = two.clone();
        changed[at] ^= 1;
        assert!(open.open(&changed).is_err(), "{at}");
    }
    assert_eq!(open.open(&two).unwrap(), [7; 100_000]);
}
