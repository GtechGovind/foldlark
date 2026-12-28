use std::time::{Duration, Instant};

use super::*;

#[test]
fn wildcards_describe_the_whole_name() {
    let fits = |typed, name: &str| Pattern::wildcards(typed).unwrap().fits(name.as_bytes());
    assert!(fits("*.pdf", "a.pdf") && !fits("*.pdf", "a.pdf.txt"));
    assert!(fits("img_??.jpg", "img_12.jpg") && !fits("img_??.jpg", "img_123.jpg"));
    assert!(fits("*.*", "no ending") && fits("a(1)*", "a(1).txt") && fits("*ü?", "xüa"));
}

#[test]
fn a_regular_expression_can_match_anywhere_and_capitals_do_not_matter() {
    let fits = |typed, name: &str| Pattern::regex(typed).unwrap().fits(name.as_bytes());
    assert!(fits(r"IMG_\d+", "my img_7.jpg") && !fits(r"^img_\d+$", "my img_7"));
    assert!(Pattern::regex("(a").is_none());
}

/// Such patterns take forever in many programs.
#[test]
fn a_pattern_that_would_take_forever_is_refused_or_fast() {
    assert!(Pattern::regex(r"((\w{100}){100}){100}").is_none());
    let name = "a".repeat(254) + "!";
    let started = Instant::now();
    for typed in ["(a+)+$", "(a|aa)+$", "(.*)(.*)(.*)(.*)(.*)x", "(a?){50}a{50}b"] {
        let pattern = Pattern::regex(typed).unwrap();
        (0..100).for_each(|_| assert!(!pattern.fits(name.as_bytes()), "{typed}"));
    }
    assert!(started.elapsed() < Duration::from_secs(5));
}
