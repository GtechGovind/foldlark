use super::*;

#[test]
fn every_name_goes_into_an_address_and_back() {
    let path = to_name("a b/ü".split('/').next().unwrap().as_bytes()) + "/" + &to_name("ü?*%".as_bytes());
    assert_eq!(encode_path(&path), "a%20b/%C3%BC%3F%2A%25");
    assert_eq!(decode("a%20b%ff").unwrap(), b"a b\xff");
    for text in ["%", "%1", "%zz", "%+1", "%é"] {
        assert!(decode(text).is_none(), "{text}");
    }
    assert_eq!(safe_name(b"a").as_deref(), Some("a"));
    for name in [&b""[..], b".", b"..", b"a/b", b"a\0"] {
        assert_eq!(safe_name(name), None);
    }
}
