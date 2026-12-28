use super::*;

#[test]
fn only_plain_names_reach_the_address() {
    for good in ["update-x64.txt", "0.2.0", "Undofold-0.2.0-x64-setup.exe"] {
        assert_eq!(name(good), Ok(good));
    }
    for bad in ["", "..", ".", "../a", "a/b", r"a\b", "a?b", "a#b", "a%2fb", "a b", "a\nb", "ä"] {
        assert_eq!(name(bad), Err("bad_name"), "{bad}");
    }
}

#[test]
fn our_releases_are_read_safely() {
    assert!(GITHUB.is_secure && GITHUB.releases.ends_with("/releases"));
}
