use super::*;

fn secrets(seed: u8) -> Secrets {
    Secrets { next: [0; 32], code: String::new(), pair: [seed; 32], here: [seed ^ 99; 32] }
}

/// What the two PCs of one connection keep. The first one sent.
fn both(seed: u8) -> (Known, Known) {
    let kept = |other| match meet(&[], &[], other, &secrets(seed)).unwrap() {
        Met::New(known) => known,
        _ => panic!(),
    };
    (kept(Side::Server), kept(Side::Client))
}

fn known(seed: u8) -> Known {
    both(seed).0
}

fn other(seed: u8) -> Known {
    both(seed).1
}

#[test]
fn both_sides_prove_later_that_they_met() {
    let (mine, theirs) = (vec![known(1), known(2)], vec![known(3), other(2)]);
    assert_eq!(known(2), known(2));
    assert_ne!(known(1).id, known(2).id);
    let now = secrets(9);
    for (side, back) in [(Side::Client, Side::Server), (Side::Server, Side::Client)] {
        let said = proofs(&mine, side, &now).unwrap();
        assert_eq!(meet(&theirs, &said, side, &now), Ok(Met::Known(other(2).id)));
        // Neither sent back, nor used for another connection, nor by somebody unknown.
        assert!(matches!(meet(&theirs, &said, back, &now), Ok(Met::New(_))));
        assert!(matches!(meet(&theirs, &said, side, &secrets(8)), Ok(Met::New(_))));
        assert!(matches!(meet(&[other(4)], &said, side, &now), Ok(Met::New(_))));
        // Somebody in the middle leads us to ourselves.
        assert!(matches!(meet(&mine, &said, side, &now), Ok(Met::New(_))));
    }
}

#[test]
fn strangers_see_neither_who_is_known_nor_how_many() {
    let (none, some) = (tags(&[], b"pc").unwrap(), tags(&[known(1), known(2)], b"pc").unwrap());
    assert_eq!(none.len(), some.len());
    assert!(some.len() + TAGS.len() < 255, "one text on the network is not longer");
    assert_ne!(tags(&[known(1)], b"pc").unwrap(), tags(&[known(1)], b"pc").unwrap());
    assert_eq!(recognise(&[other(5), other(2)], &some, b"pc"), Some(other(2).id));
    assert_eq!(recognise(&[other(2)], &some, b"other pc"), None);
    assert_eq!(recognise(&[known(2)], &some, b"pc"), None, "our own");
    assert_eq!(recognise(&[other(2)], &none, b"pc"), None);
    for odd in ["", "?", "AAAA"] {
        assert_eq!(recognise(&[other(2)], odd, b"pc"), None);
    }
}

#[test]
fn more_than_fit_do_no_harm_and_a_key_never_shows() {
    let many: Vec<_> = (0..40).map(known).collect();
    let said = proofs(&many, Side::Client, &secrets(0)).unwrap();
    assert_eq!(meet(&[other(0)], &said, Side::Client, &secrets(0)), Ok(Met::Known(other(0).id)));
    assert!(!format!("{:?}", many[1]).contains(&many[1].key.0));
}
