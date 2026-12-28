use super::*;

#[test]
fn base64_of_every_length() {
    for (bytes, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64(bytes.as_bytes()), text);
    }
}

#[test]
fn the_better_way_is_taken() {
    let mut login = Login::new("me".into(), "secret".into());
    assert_eq!(login.header("GET", "/").unwrap(), None);
    let asked =
        ["Basic realm=\"x\"".to_owned(), "Digest realm=\"a \\\"b\\\"\", nonce=\"n\", qop=\"auth,auth-int\"".into()];
    assert!(login.learn(&asked));
    let header = login.header("GET", "/a").unwrap().unwrap();
    assert!(header.starts_with("Digest username=\"me\", realm=\"a \\\"b\\\"\", nonce=\"n\", uri=\"/a\""), "{header}");
    assert!(header.contains("nc=00000001") && !header.contains("secret"));
    // The same question again is a no. Only a new number is not.
    assert!(!login.learn(&asked));
    assert!(login.learn(&["Digest realm=\"r\", nonce=\"m\", stale=TRUE".into()]));

    let mut login = Login::new("me".into(), "secret".into());
    assert!(login.learn(&["basic realm=x".into()]));
    assert_eq!(login.header("GET", "/").unwrap().unwrap(), "Basic bWU6c2VjcmV0");
    assert!(!login.learn(&["Basic realm=x".into()]));
    assert!(!Login::new(String::new(), String::new()).learn(&["Negotiate".into()]));
}

#[test]
fn the_proof_is_that_of_the_standard() {
    // From RFC 2617, but without the parts that change each time.
    let mut login = Login::new("Mufasa".into(), "Circle Of Life".into());
    let asked = "Digest realm=\"testrealm@host.com\", nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\"";
    assert!(login.learn(&[asked.into()]));
    let header = login.header("GET", "/dir/index.html").unwrap().unwrap();
    assert_eq!(fact(header.strip_prefix("Digest ").unwrap(), "response").unwrap(), "670fd8c2df070c60b045671b8b24ff02");
}
