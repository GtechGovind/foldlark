use super::*;
use crate::ui::text::t;

#[test]
fn every_reason_has_words() {
    let codes = ["damaged", "in_use", "no_letter", "not_found", "access_denied", "no_app", "other"];
    let texts = codes.map(|code| t(not_mounted(code)));
    for (at, text) in texts.iter().enumerate() {
        assert!(text.contains(' ') && !texts[..at].contains(text), "{text}");
    }
}
