use super::*;

#[test]
fn known_results() {
    let of = |kind| hex(&hash(kind, b"abc").unwrap());
    assert_eq!(of(Kind::Md5), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(of(Kind::Sha1), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(of(Kind::Sha256), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    // From RFC 4231, the second test case.
    assert_eq!(
        hex(&sign(b"Jefe", b"what do ya want for nothing?").unwrap()),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn pieces_give_the_same_as_all_at_once() {
    let mut pieces = Hash::new(Kind::Sha256).unwrap();
    pieces.add(b"a").unwrap();
    pieces.add(b"").unwrap();
    pieces.add(b"bc").unwrap();
    assert_eq!(pieces.finish().unwrap(), hash(Kind::Sha256, b"abc").unwrap());
    // A secret may be empty.
    assert_eq!(sign(b"", b"").unwrap().len(), 32);
}
