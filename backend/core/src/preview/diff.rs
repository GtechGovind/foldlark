//! Which lines two texts share, so that both can be shown side by side.

use std::{collections::HashMap, ops::Range};

/// More steps than this take too long. The rest is then shown as one difference.
const MOST_STEPS: usize = 2_000;

/// One line of the screen: a line of the left text, of the right one, or of both. Numbers count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beside {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub is_same: bool,
}

/// Puts equal lines beside each other. Changed lines stand beside what replaced them.
pub fn side_by_side(left: &[String], right: &[String]) -> Vec<Beside> {
    // Numbers are much quicker to compare than lines.
    let mut known: HashMap<&str, u32> = HashMap::new();
    let mut number = |line| {
        let next = known.len() as u32;
        *known.entry(line).or_insert(next)
    };
    let one: Vec<u32> = left.iter().map(|line| number(line.as_str())).collect();
    let other: Vec<u32> = right.iter().map(|line| number(line.as_str())).collect();

    let mut rows = Vec::with_capacity(one.len().max(other.len()));
    let (mut at, mut beside) = (0, 0);
    for (left, right) in shared(&one, &other) {
        changed(&mut rows, at..left, beside..right);
        rows.push(Beside { left: Some(left), right: Some(right), is_same: true });
        (at, beside) = (left + 1, right + 1);
    }
    changed(&mut rows, at..one.len(), beside..other.len());
    rows
}

fn changed(rows: &mut Vec<Beside>, left: Range<usize>, right: Range<usize>) {
    let line = |lines: &Range<usize>, at: usize| Some(lines.start + at).filter(|line| *line < lines.end);
    for at in 0..left.len().max(right.len()) {
        rows.push(Beside { left: line(&left, at), right: line(&right, at), is_same: false });
    }
}

/// The longest list of equal lines in the same order, found with the way of Myers: with the fewest changes first.
fn shared(left: &[u32], right: &[u32]) -> Vec<(usize, usize)> {
    let start = left.iter().zip(right).take_while(|(one, other)| one == other).count();
    let end =
        left[start..].iter().rev().zip(right[start..].iter().rev()).take_while(|(one, other)| one == other).count();
    let mut found: Vec<_> = (0..start).map(|at| (at, at)).collect();
    let middle = middle(&left[start..left.len() - end], &right[start..right.len() - end]);
    found.extend(middle.into_iter().map(|(one, other)| (one + start, other + start)));
    found.extend((0..end).rev().map(|back| (left.len() - 1 - back, right.len() - 1 - back)));
    found
}

fn middle(left: &[u32], right: &[u32]) -> Vec<(usize, usize)> {
    let (width, height) = (left.len() as i32, right.len() as i32);
    let most = (left.len() + right.len()).min(MOST_STEPS);
    // For each diagonal, how far to the right the best way with so many changes has come.
    let mut far = vec![0i32; 2 * most + 3];
    let middle = most as i32 + 1;
    let mut trace: Vec<Vec<i32>> = Vec::new();
    for steps in 0..=most as i32 {
        trace.push(far[(middle - steps - 1) as usize..=(middle + steps + 1) as usize].to_vec());
        for diagonal in (-steps..=steps).step_by(2) {
            let at = (middle + diagonal) as usize;
            let goes_down = diagonal == -steps || diagonal != steps && far[at - 1] < far[at + 1];
            let mut x = if goes_down { far[at + 1] } else { far[at - 1] + 1 };
            let mut y = x - diagonal;
            while x < width && y < height && y >= 0 && left[x as usize] == right[y as usize] {
                x += 1;
                y += 1;
            }
            far[at] = x;
            if diagonal == width - height && x >= width {
                return walk_back(&trace, width, height);
            }
        }
    }
    Vec::new()
}

fn walk_back(trace: &[Vec<i32>], mut x: i32, mut y: i32) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (steps, far) in trace.iter().enumerate().rev() {
        let steps = steps as i32;
        let of = |diagonal: i32| far[(diagonal + steps + 1) as usize];
        let diagonal = x - y;
        let goes_down = diagonal == -steps || diagonal != steps && of(diagonal - 1) < of(diagonal + 1);
        let before = if goes_down { diagonal + 1 } else { diagonal - 1 };
        let (from_x, from_y) = if steps == 0 { (0, 0) } else { (of(before), of(before) - before) };
        while x > from_x && y > from_y {
            x -= 1;
            y -= 1;
            found.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    found.reverse();
    found
}

#[cfg(test)]
#[path = "../../tests/unit/preview/diff.rs"]
mod tests;
