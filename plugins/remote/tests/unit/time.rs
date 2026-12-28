use super::*;

#[test]
fn dates_become_seconds_and_come_back() {
    let day = |year, month, day| Date { year, month, day };
    assert_eq!(seconds(day(1970, 1, 1), 0, 0, 0), Some(0));
    assert_eq!(seconds(day(2024, 2, 29), 12, 30, 15), Some(1_709_209_815));
    assert_eq!(seconds(day(2023, 2, 29), 0, 0, 0), None);
    for (month, date) in [(0, 1), (13, 1), (4, 31), (1, 0), (1, 32)] {
        assert_eq!(seconds(day(2024, month, date), 0, 0, 0), None);
    }
    assert_eq!(seconds(day(2024, 1, 1), 24, 0, 0), None);
    assert_eq!(compact(1_709_209_815), "20240229123015");
    // Every day of 200 years.
    for days in 0..73_000 {
        let date = date_of(days);
        assert_eq!(seconds(date, 0, 0, 0), Some(days * DAY));
    }
}

#[test]
fn dates_of_the_web() {
    assert_eq!(from_web("Thu, 29 Feb 2024 12:30:15 GMT"), Some(1_709_209_815));
    assert_eq!(from_iso("2024-02-29T12:30:15.000Z"), Some(1_709_209_815));
    for text in ["", "Thu, 29", "Thu, 29 Foo 2024 12:30:15 GMT", "2024-02-29"] {
        assert_eq!((from_web(text), from_iso(text)), (None, None));
    }
}
