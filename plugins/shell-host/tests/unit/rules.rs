use super::*;

#[test]
fn blocked_wins_over_approved() {
    let [one, two, three] = [1, 2, 3].map(GUID::from_u128);
    let open = Rules { blocked: vec![one], approved: None };
    assert!(!open.allows(&one) && open.allows(&two));
    let strict = Rules { blocked: vec![one], approved: Some(vec![one, two]) };
    assert!(!strict.allows(&one) && strict.allows(&two) && !strict.allows(&three));
}
