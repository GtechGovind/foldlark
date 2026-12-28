use super::*;

#[test]
fn contents_are_called_as_git_calls_them() {
    // What `git hash-object` says about "hello\n" and an empty file.
    let of = |bytes: &[u8]| backend_system::security::hash::hex(&named(Kind::Sha1, bytes).unwrap());
    assert_eq!(of(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    assert_eq!(of(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    assert_eq!(with_plain_ends(b"a\r\nb\rc\r\n"), b"a\nb\rc\n");
}
