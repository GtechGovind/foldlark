use super::*;

#[test]
fn parts_are_counted_once() {
    let mut spans = Spans::default();
    assert!(!spans.touched);
    for part in [(10, 20), (0, 5), (15, 30), (5, 10), (40, 41), (0, 3)] {
        spans.add(part);
    }
    assert_eq!((spans.count(), &spans.parts[..]), (31, &[(0, 30), (40, 41)][..]));
    spans.add((0, 100));
    assert_eq!(spans.count(), 100);
    let mut empty = Spans::default();
    empty.add((0, 0));
    assert!(empty.touched && empty.count() == 0);
}
