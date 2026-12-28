use super::*;

#[test]
fn a_late_second_press_corrects_the_first() {
    let press = |key: &str| Press { ctrl: true, alt: false, shift: false, key: key.into() };
    let one = joined(None, Duration::ZERO, press("j"));
    let two = joined(Some(one.clone()), Duration::from_millis(400), press("k"));
    assert_eq!(two, Keys { first: press("j"), then: Some(press("k")) });
    assert_eq!(joined(Some(one), Duration::from_secs(3), press("k")), Keys { first: press("k"), then: None });
    assert_eq!(joined(Some(two), Duration::ZERO, press("s")), Keys { first: press("s"), then: None });
}
