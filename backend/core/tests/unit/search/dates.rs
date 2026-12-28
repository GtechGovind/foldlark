use super::*;

type Day = (i64, usize, i64);

fn dates(typed: &str) -> Option<(Day, Day)> {
    days(typed).map(|(first, end)| (calendar(first), calendar(end)))
}

#[test]
fn a_year_a_month_and_a_day_have_a_first_and_an_end_day() {
    assert_eq!(dates("2024"), Some(((2024, 1, 1), (2025, 1, 1))));
    assert_eq!(dates("2024-2"), Some(((2024, 2, 1), (2024, 3, 1))));
    assert_eq!(dates("2024-12"), Some(((2024, 12, 1), (2025, 1, 1))));
    assert_eq!(dates("2024-02-29"), Some(((2024, 2, 29), (2024, 3, 1))));
    assert_eq!(days("1970-01-01"), Some((0, 1)));
    for month in 1..=12 {
        assert_eq!(calendar(first(1999, month)), (1999, month as usize, 1));
    }
}

#[test]
fn a_day_that_never_was_is_no_date() {
    for typed in ["2023-02-29", "2024-13", "2024-00-01", "2024-01-32", "2024-05-31-1", "24", "+2024", "x", ""] {
        assert_eq!(days(typed), None, "{typed}");
    }
    assert!(["", "2", "202", "2024-", "2024-05-"].into_iter().all(is_unfinished));
    assert!(!["2024-13", "may", "2024-02-30"].into_iter().any(is_unfinished));
}
