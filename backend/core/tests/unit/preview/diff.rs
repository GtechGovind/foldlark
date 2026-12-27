use super::*;

fn lines(text: &str) -> Vec<String> {
    text.chars().map(String::from).collect()
}

/// Such as `=a`, `-b` for only left, `+c` for only right and `b>c` for a changed line.
fn show(left: &str, right: &str) -> Vec<String> {
    let (left, right) = (lines(left), lines(right));
    side_by_side(&left, &right)
        .into_iter()
        .map(|row| match (row.left, row.right) {
            (Some(one), Some(other)) if row.is_same => {
                assert_eq!(left[one], right[other]);
                format!("={}", left[one])
            }
            (Some(one), Some(other)) => format!("{}>{}", left[one], right[other]),
            (Some(one), None) => format!("-{}", left[one]),
            (None, Some(other)) => format!("+{}", right[other]),
            (None, None) => unreachable!(),
        })
        .collect()
}

#[test]
fn equal_lines_stand_beside_each_other() {
    assert_eq!(show("abc", "abc"), ["=a", "=b", "=c"]);
    assert_eq!(show("abc", "axc"), ["=a", "b>x", "=c"]);
    assert_eq!(show("abcd", "ad"), ["=a", "-b", "-c", "=d"]);
    assert_eq!(show("ad", "abcd"), ["=a", "+b", "+c", "=d"]);
    assert_eq!(show("", "ab"), ["+a", "+b"]);
    assert!(show("", "").is_empty());
}

#[test]
fn every_line_comes_once_and_in_order_whatever_the_texts_are() {
    let mut seed = 7_u32;
    let mut next = |most: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % most
    };
    for _ in 0..500 {
        let mut text = || -> Vec<String> { (0..next(12)).map(|_| next(4).to_string()).collect() };
        let (left, right) = (text(), text());
        let rows = side_by_side(&left, &right);
        assert!(rows.iter().filter_map(|row| row.left).eq(0..left.len()));
        assert!(rows.iter().filter_map(|row| row.right).eq(0..right.len()));
        let same: Vec<_> = rows.iter().filter(|row| row.is_same).collect();
        assert!(same.iter().all(|row| left[row.left.unwrap()] == right[row.right.unwrap()]));
        assert_eq!(same.len(), longest(&left, &right));
    }
}

/// The slow and simple way to count the lines that can be shared.
fn longest(left: &[String], right: &[String]) -> usize {
    let mut table = vec![vec![0; right.len() + 1]; left.len() + 1];
    for (at, one) in left.iter().enumerate() {
        for (beside, other) in right.iter().enumerate() {
            table[at + 1][beside + 1] =
                if one == other { table[at][beside] + 1 } else { table[at][beside + 1].max(table[at + 1][beside]) };
        }
    }
    table[left.len()][right.len()]
}

#[test]
fn texts_with_nothing_in_common_end_soon() {
    let make = |name: &str| (0..20_000).map(|at| format!("{name}{at}")).collect::<Vec<_>>();
    assert_eq!(side_by_side(&make("a"), &make("b")).len(), 20_000);
}
