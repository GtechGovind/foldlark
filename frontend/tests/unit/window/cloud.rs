use super::*;
use crate::ui::text::t;

#[test]
fn every_end_has_its_own_words() {
    let kept = |done, failed| Kept { done, failed };
    let all = [
        said(kept(3, 0), Keep::OnThisPc),
        said(kept(3, 0), Keep::Online),
        said(kept(2, 1), Keep::Online),
        said(kept(0, 3), Keep::OnThisPc),
    ];
    for (at, key) in all.iter().enumerate() {
        assert_ne!(t(key), *key);
        assert!(!all[..at].contains(key));
    }
}
