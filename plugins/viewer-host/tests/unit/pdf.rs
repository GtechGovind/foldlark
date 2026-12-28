use super::*;

fn line(text: &str) -> Line {
    let edges = (0..=text.chars().count()).map(|at| at as f32).collect();
    Line { text: text.into(), edges, top: 0., bottom: 0. }
}

#[test]
fn words_are_found_in_any_case_and_over_two_lines() {
    let lines = [line("The Quick brown"), line("fox jumps"), line("QUICK")];
    assert_eq!(places(&lines, "quick"), [(0, 4, 9), (2, 0, 5)]);
    assert_eq!(places(&lines, "brown  fox"), [(0, 10, 15), (1, 0, 3)]);
    assert_eq!(places(&lines, "ÉTÉ"), []);
    assert_eq!(places(&lines, "  "), []);
    assert_eq!(places(&[line("aaaa")], "aa"), [(0, 0, 2), (0, 2, 4)]);
}
