//! Line differences (Myers' algorithm).
use std::ops::Range;

/// Beyond this many edits, the whole changed region counts as one difference.
const MAX_EDITS: usize = 1000;
const CONTEXT: usize = 3;

/// Lines `old` were replaced by lines `new`; either may be empty.
#[derive(Debug)]
pub struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Added,
    Modified,
    /// Lines disappeared just before this one.
    Removed,
}

/// The lines of a text, without their endings.
pub fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// Pairs of equal lines `(old, new)`, or `None` past the limit.
fn matching(a: &[&str], b: &[&str]) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let limit = MAX_EDITS.min(a.len() + b.len()) as isize;
    // Furthest x reached on diagonal k = x - y, kept after each step.
    let mut reach = vec![0isize; 2 * limit as usize + 3];
    let index = |k: isize| (k + limit + 1) as usize;
    let mut steps: Vec<Vec<isize>> = Vec::new();
    for d in 0..=limit {
        for k in (-d..=d).step_by(2) {
            let down = k == -d || (k != d && reach[index(k - 1)] < reach[index(k + 1)]);
            let mut x = if down { reach[index(k + 1)] } else { reach[index(k - 1)] + 1 };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            reach[index(k)] = x;
            if x >= n && x - k >= m {
                return Some(backtrack(&steps, n, m, d));
            }
        }
        steps.push((-d..=d).map(|k| reach[index(k)]).collect());
    }
    None
}

fn backtrack(steps: &[Vec<isize>], n: isize, m: isize, edits: isize) -> Vec<(usize, usize)> {
    let (mut x, mut y, mut pairs) = (n, m, Vec::new());
    for d in (1..=edits).rev() {
        let previous = &steps[(d - 1) as usize];
        // Values of step d-1, for diagonals -(d-1)..=(d-1).
        let at = |k: isize| previous.get((k + d - 1) as usize).copied().unwrap_or(-1);
        let k = x - y;
        let down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let from_k = if down { k + 1 } else { k - 1 };
        let from_x = at(from_k);
        let from_y = from_x - from_k;
        // Where the run of equal lines started, after the single edit.
        let start_x = if down { from_x } else { from_x + 1 };
        while x > start_x {
            (x, y) = (x - 1, y - 1);
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    while x > 0 && y > 0 {
        (x, y) = (x - 1, y - 1);
        pairs.push((x as usize, y as usize));
    }
    pairs.reverse();
    pairs
}

pub fn diff_lines(old: &[&str], new: &[&str]) -> Vec<Hunk> {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[prefix..], &new[prefix..]);
    let suffix = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[..a.len() - suffix], &b[..b.len() - suffix]);
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let mut pairs = matching(a, b).unwrap_or_default();
    pairs.push((a.len(), b.len()));
    let (mut hunks, mut x, mut y) = (Vec::new(), 0, 0);
    for (next_x, next_y) in pairs {
        if next_x > x || next_y > y {
            let old = prefix + x..prefix + next_x;
            hunks.push(Hunk { old, new: prefix + y..prefix + next_y });
        }
        (x, y) = (next_x + 1, next_y + 1);
    }
    hunks
}

/// What to show beside each line of the new text.
pub fn markers(hunks: &[Hunk], new_len: usize) -> Vec<(usize, Change)> {
    let mut marks = Vec::new();
    for hunk in hunks {
        if hunk.new.is_empty() {
            marks.push((hunk.new.start.min(new_len.saturating_sub(1)), Change::Removed));
            continue;
        }
        let change = if hunk.old.is_empty() { Change::Added } else { Change::Modified };
        marks.extend(hunk.new.clone().map(|line| (line, change)));
    }
    marks
}

fn span(range: &Range<usize>) -> String {
    // An empty range is named by the line before it.
    let first = if range.is_empty() { range.start } else { range.start + 1 };
    format!("{first},{}", range.len())
}

/// The difference in the usual format; empty when there is none.
pub fn unified(name: &str, old: &[&str], new: &[&str]) -> String {
    let hunks = diff_lines(old, new);
    if hunks.is_empty() {
        return String::new();
    }
    let mut text = format!("--- a/{name}\n+++ b/{name}\n");
    let line = |sign: char, content: &str| format!("{sign}{content}\n");
    // Hunks whose contexts touch are shown together.
    for group in hunks.chunk_by(|a, b| b.old.start - a.old.end <= 2 * CONTEXT) {
        let (first, last) = (&group[0], &group[group.len() - 1]);
        let before = CONTEXT.min(first.old.start);
        let after = CONTEXT.min(old.len() - last.old.end);
        let from = first.old.start - before..last.old.end + after;
        let to = first.new.start - before..last.new.end + after;
        text.push_str(&format!("@@ -{} +{} @@\n", span(&from), span(&to)));
        let mut at = from.start;
        for hunk in group {
            old[at..hunk.old.start].iter().for_each(|l| text.push_str(&line(' ', l)));
            old[hunk.old.clone()].iter().for_each(|l| text.push_str(&line('-', l)));
            new[hunk.new.clone()].iter().for_each(|l| text.push_str(&line('+', l)));
            at = hunk.old.end;
        }
        old[at..from.end].iter().for_each(|l| text.push_str(&line(' ', l)));
    }
    text
}
