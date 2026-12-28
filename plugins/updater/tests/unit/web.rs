use super::*;

#[test]
fn the_computer_is_found_in_an_address() {
    assert_eq!(host("https://files.example.com/a/b?c"), Some("files.example.com"));
    assert_eq!(host("http://127.0.0.1:8080/a\0"), Some("127.0.0.1"));
    assert_eq!((host("no address"), host("https:///a")), (None, None));
}
