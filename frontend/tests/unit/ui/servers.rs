use backend_engine::remote::reasons;

use super::*;

#[test]
fn every_code_about_servers_has_words() {
    for key in PROBLEMS {
        assert_ne!(t(key), key);
    }
    for code in reasons() {
        assert!(server_problem(code).is_some(), "{code}");
    }
    assert_eq!(server_problem("access_denied"), None);
}
