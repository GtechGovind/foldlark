use super::*;
use crate::{crypto::sha256, test_place::noise};

#[test]
fn the_service_is_the_one_of_quick_share() {
    let hash = sha256(b"NearbySharing").unwrap();
    let name: String = hash[..6].iter().map(|byte| format!("{byte:02X}")).collect();
    assert_eq!(SERVICE, format!("_{name}._tcp.local"));
    assert_eq!(HASH, hash[..3]);
}

#[test]
fn others_find_us_under_our_name() {
    let me = Me::new("Living room PC").unwrap();
    assert_eq!(id(&me.record()).unwrap(), me.id);
    assert_eq!(describe(&me.description), Some((Some("Living room PC".into()), Kind::Computer)));
    // A record may hold 255 bytes, and the text form is longer.
    let long = Me::new(&"ü".repeat(200)).unwrap();
    assert!(text(&long.description).len() < 200);
    assert_eq!(describe(&long.description).unwrap().0.unwrap(), "ü".repeat(30));
    assert_ne!(me.id, Me::new("x").unwrap().id);
}

#[test]
fn other_descriptions_are_read_with_care() {
    let phone = |first: u8, name: &[u8]| [&[first], &[0; 16][..], &[name.len() as u8], name].concat();
    assert_eq!(describe(&phone(0b10, b"Pixel")), Some((Some("Pixel".into()), Kind::Phone)));
    assert_eq!(describe(&phone(0b100, "a\u{202E}\n b/..".as_bytes())), Some((Some("a b".into()), Kind::Tablet)));
    // Hidden: only the first 17 bytes.
    assert_eq!(describe(&[&[0b10010][..], &[0; 16]].concat()), Some((None, Kind::Phone)));
    for bad in [&[][..], &[2], &[2; 17], &[&[2][..], &[0; 16], &[9], b"short"].concat(), &phone(2, &[0xFF])] {
        assert_eq!(describe(bad), None);
    }
    for bad in ["", "Iw", "AAAA", "hello world", "I0FCQ0T8n14"] {
        let _ = id(bad);
    }
    assert_eq!(id(&text(b"\x23AB/D\xFC\x9F\x5E\0\0")), None);
    assert_eq!(id(&text(b"\x23ABCD\x00\x9F\x5E\0\0")), None);
    for seed in 0..2000 {
        let _ = (describe(&noise(seed, 30)), clean(&String::from_utf8_lossy(&noise(seed, 90))));
    }
}
