use super::*;

fn apart(address: &str) -> Server {
    let mut server = Server::default();
    take_apart(address, &mut server);
    server
}

#[test]
fn a_pasted_address_fills_the_other_boxes() {
    let server = apart("https://me:secret@files.example.com:8443/shared/team/");
    assert_eq!((server.host.as_str(), server.port, server.user.as_str()), ("files.example.com", Some(8443), "me"));
    assert_eq!((server.folder.as_str(), server.is_plain), ("shared/team", false));
    assert!(apart("http://box").is_plain);
    assert_eq!(apart("anna@10.0.0.4").host, "10.0.0.4");
    // Colons that belong to the address.
    assert_eq!((apart("fe80::1").host.as_str(), apart("fe80::1").port), ("fe80::1", None));
    assert_eq!((apart("[fe80::1]:2222").host.as_str(), apart("[fe80::1]:2222").port), ("[fe80::1]", Some(2222)));
    assert_eq!(apart("name:port").host, "name:port");
}

#[test]
fn what_the_user_typed_counts_more_than_the_address() {
    let mut server = Server { user: "anna".into(), folder: "docs".into(), port: Some(22), ..Server::default() };
    take_apart("bob@host:2222/other", &mut server);
    assert_eq!((server.user.as_str(), server.folder.as_str(), server.port), ("anna", "docs", Some(22)));
    assert_eq!(server.host, "host");
}
