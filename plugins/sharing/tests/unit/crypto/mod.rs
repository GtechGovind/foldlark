use super::*;

pub fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<_> = text.chars().filter_map(|digit| digit.to_digit(16)).collect();
    digits.chunks(2).map(|two| (two[0] * 16 + two[1]) as u8).collect()
}

#[test]
fn digests_are_the_published_ones() {
    // FIPS 180-2.
    let abc = hex("ba7816bf 8f01cfea 414140de 5dae2223 b00361a3 96177a9c b410ff61 f20015ad");
    assert_eq!(sha256(b"abc").unwrap()[..], abc);
    assert_eq!(sha512(b"abc").unwrap()[..8], hex("ddaf35a193617aba"));
    // RFC 4231, case 2.
    let signed = hex("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    assert_eq!(hmac(b"Jefe", b"what do ya want for nothing?").unwrap()[..], signed);
    // RFC 5869, case 1, of which we use the first block.
    let key = hkdf(&[0x0b; 22], &hex("000102030405060708090a0b0c"), &hex("f0f1f2f3f4f5f6f7f8f9")).unwrap();
    assert_eq!(key[..], hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf"));
}

#[test]
fn the_cipher_is_the_published_one() {
    // NIST SP 800-38A, F.2.5, first block.
    let key: [u8; 32] = hex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4").try_into().unwrap();
    let start: [u8; 16] = hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
    let plain = hex("6bc1bee22e409f96e93d7e117393172a");
    let secret = encrypt(&key, start, &plain).unwrap();
    assert_eq!((secret.len(), &secret[..16]), (32, &hex("f58c4c04d6e5f1ba779eabfb5f7bfbd6")[..]));
    assert_eq!(decrypt(&key, start, &secret).unwrap(), plain);
    for size in [0, 1, 15, 16, 17, 1000] {
        let plain = vec![7; size];
        assert_eq!(decrypt(&key, start, &encrypt(&key, start, &plain).unwrap()).unwrap(), plain);
    }
    for wrong in [0, 1, 15, 17, 48] {
        assert!(decrypt(&key, start, &vec![1; wrong]).is_err(), "{wrong}");
    }
}

#[test]
fn texts_for_addresses_go_both_ways() {
    // RFC 4648, section 10.
    for (plain, coded) in [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v"), ("foob", "Zm9vYg")] {
        assert_eq!(text(plain.as_bytes()), coded);
        assert_eq!(bytes(coded).unwrap(), plain.as_bytes());
    }
    assert_eq!(text(&[0xFB, 0xFF]), "-_8");
    assert_eq!(bytes("Zg==").unwrap(), b"f");
    assert_eq!((bytes("Z"), bytes("Zg*"), bytes("ü")), (None, None, None));
}

#[test]
fn only_equal_bytes_are_the_same() {
    assert!(same(b"abc", b"abc") && same(b"", b""));
    assert!(!same(b"abc", b"abd") && !same(b"abc", b"ab"));
    assert_ne!(random::<16>().unwrap(), random::<16>().unwrap());
}
