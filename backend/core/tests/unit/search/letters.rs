use super::*;

#[test]
fn capitals_become_small_in_any_language() {
    let small: String = "ReÉÑ ÄŽ ПРИ ΣΑΣ İI 報".chars().map(small_letter).collect();
    assert_eq!(small, "reéñ äž при σασ ii 報");
}
