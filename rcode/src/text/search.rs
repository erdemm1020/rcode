//! Plain text search (Knuth-Morris-Pratt over chars, no copy of the text).
use ropey::Rope;
use std::ops::Range;

pub struct Matcher {
    needle: Vec<char>,
    fail: Vec<usize>,
    case_sensitive: bool,
}

/// One char in, one char out, so positions are preserved.
fn fold(c: char, case_sensitive: bool) -> char {
    if case_sensitive {
        c
    } else if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

impl Matcher {
    pub fn new(query: &str, case_sensitive: bool) -> Self {
        let needle: Vec<char> = query.chars().map(|c| fold(c, case_sensitive)).collect();
        let mut fail = vec![0; needle.len()];
        let mut k = 0;
        for i in 1..needle.len() {
            while k > 0 && needle[i] != needle[k] {
                k = fail[k - 1];
            }
            k += usize::from(needle[i] == needle[k]);
            fail[i] = k;
        }
        Self { needle, fail, case_sensitive }
    }

    /// Start offsets of non-overlapping matches in `chars`.
    pub fn matches<'a>(
        &'a self,
        chars: impl Iterator<Item = char> + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        let mut k = 0;
        chars.enumerate().filter_map(move |(i, c)| {
            let c = fold(c, self.case_sensitive);
            while k > 0 && self.needle[k] != c {
                k = self.fail[k - 1];
            }
            if self.needle.get(k) == Some(&c) {
                k += 1;
            }
            if k > 0 && k == self.needle.len() {
                k = 0;
                return Some(i + 1 - self.needle.len());
            }
            None
        })
    }
}

/// Chunk by chunk, faster than the rope's own char iterator.
fn chars(rope: &Rope, range: Range<usize>) -> impl Iterator<Item = char> {
    rope.slice(range).chunks().flat_map(str::chars)
}

/// First match starting at or after `from`, wrapping to the top.
pub fn find_next(
    rope: &Rope,
    query: &str,
    from: usize,
    case_sensitive: bool,
) -> Option<Range<usize>> {
    let m = Matcher::new(query, case_sensitive);
    let end = rope.len_chars();
    let from = from.min(end);
    // After wrapping, only matches starting before `from` are left to find.
    let wrapped = (from + m.needle.len()).saturating_sub(1).min(end);
    let start = m
        .matches(chars(rope, from..end))
        .next()
        .map(|i| i + from)
        .or_else(|| m.matches(chars(rope, 0..wrapped)).next())?;
    Some(start..start + m.needle.len())
}

/// Last match starting before `before`, wrapping to the bottom.
pub fn find_prev(
    rope: &Rope,
    query: &str,
    before: usize,
    case_sensitive: bool,
) -> Option<Range<usize>> {
    let m = Matcher::new(query, case_sensitive);
    let (mut prev, mut last) = (None, None);
    for i in m.matches(chars(rope, 0..rope.len_chars())) {
        if i < before {
            prev = Some(i);
        }
        last = Some(i);
    }
    let start = prev.or(last)?;
    Some(start..start + m.needle.len())
}

pub fn find_all(rope: &Rope, query: &str, case_sensitive: bool) -> Vec<usize> {
    Matcher::new(query, case_sensitive).matches(chars(rope, 0..rope.len_chars())).collect()
}
