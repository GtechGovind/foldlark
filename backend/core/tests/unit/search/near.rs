use super::*;

fn near(typed: &str, name: &str) -> bool {
    let words: Vec<String> = typed.split(' ').map(String::from).collect();
    Near::new(&words).is_some_and(|near| near.fits(name.as_bytes()))
}

#[test]
fn one_small_mistake_still_finds_the_name() {
    for typed in ["reprot", "reort", "repport", "rebort", "eport", "report"] {
        assert!(near(typed, "yearly-report 2024.txt"), "{typed}");
    }
    assert!(!near("rebrot", "report.txt"), "two mistakes in a short word");
    assert!(near("presentatoin", "presentation.pptx") && near("prezentatoin", "presentation.pptx"));
    // What is still being typed counts too.
    assert!(near("presnta", "presentation.pptx"));
    assert!(near("übersciht", "übersicht.pdf"));
}

#[test]
fn numbers_and_short_words_have_to_be_right() {
    assert!(Near::new(&["2024".into(), "cat".into()]).is_none());
    assert!(near("reprot 2024", "report 2024.txt") && !near("reprot 2024", "report 2023.txt"));
    assert!(!near("reprot cat", "report car.txt"));
    assert!(near("reprot a", "report car.txt"), "a short word may be anywhere, as always");
}

#[test]
fn very_long_words_and_names_that_are_no_text_do_no_harm() {
    let long = "a".repeat(400);
    assert!(Near::new(std::slice::from_ref(&long)).is_none());
    assert!(!near("letter", &long));
    assert!(!Near::new(&["letter".into()]).unwrap().fits(&[0xff, 0xfe]));
}
