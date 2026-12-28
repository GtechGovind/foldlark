use windows::Win32::Security::Cryptography::{BCRYPT_ECCPRIVATE_BLOB, BCRYPT_ECDH_PRIVATE_P256_MAGIC};

use super::{super::tests::hex, *};

fn pair(public: &[u8], private: &[u8]) -> KeyPair {
    let blob = [&BCRYPT_ECDH_PRIVATE_P256_MAGIC.to_le_bytes(), &32_u32.to_le_bytes(), public, private].concat();
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: `key` lives during the call.
    let status =
        unsafe { BCryptImportKeyPair(BCRYPT_ECDH_P256_ALG_HANDLE, None, BCRYPT_ECCPRIVATE_BLOB, &mut key, &blob, 0) };
    done(status).unwrap();
    KeyPair::of(Key(key)).unwrap()
}

#[test]
fn the_secret_is_the_published_one() {
    // RFC 5903, section 8.1.
    let private = hex("C88F01F510D9AC3F70A292DAA2316DE544E9AAB8AFE84049C62A9C57862D1433");
    let public = hex(concat!(
        "DAD0B65394221CF9B051E1FECA5787D098DFE637FC90B9EF945D0C3772581180",
        "5271A0461CDB8252D61F1C456FA3E59AB1F45B33ACCF5F58389E0577B8990BB3",
    ));
    let other = hex(concat!(
        "D12DFB5289C8D4F81208B70270398C342296970A0BCCB74C736FC7554494BF63",
        "56FBF3CA366CC23E8157854C13C58D6AAC23F046ADA30F8353E74F33039872AB",
    ));
    let secret = pair(&public, &private).agree(&other.try_into().unwrap()).unwrap();
    assert_eq!(secret[..], hex("D6840F6B42F6EDAFD13116E0E12565202FEF8E9ECE7DCE03812464D04B9442DE"));
}

#[test]
fn both_sides_find_the_same_and_bad_points_are_refused() {
    let (one, other) = (KeyPair::new().unwrap(), KeyPair::new().unwrap());
    assert_eq!(one.agree(&other.public).unwrap(), other.agree(&one.public).unwrap());
    assert!(one.agree(&[0; 64]).is_err());
    let mut off = other.public;
    off[63] ^= 1;
    assert!(one.agree(&off).is_err());
}
