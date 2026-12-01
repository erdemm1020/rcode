use rcode::text::layout::{char_at_col, col_of, graphemes, skip_to};
use unicode_segmentation::UnicodeSegmentation;

#[test]
fn the_fast_path_splits_like_unicode_segmentation() {
    let line = "ab\te\u{301}c 👩‍👩‍👧x🇫🇷\u{1b}1\u{fe0f}\u{20e3}z";
    let expected: Vec<&str> = line.graphemes(true).collect();
    assert_eq!(graphemes(line).collect::<Vec<_>>(), expected);
}

#[test]
fn columns_with_tabs_and_wide_characters() {
    assert_eq!(col_of("a\t日b", 3, 4), 6);
    assert_eq!(char_at_col("a\t日b", 5, 4), 2);
}

#[test]
fn skipping_stops_at_the_grapheme_covering_the_column() {
    // (byte offset, char offset, column)
    assert_eq!(skip_to("abcdef", 3, 4), (3, 3, 3));
    assert_eq!(skip_to("é\tx", 2, 4), (2, 1, 1));
    assert_eq!(skip_to("ab", 10, 4), (2, 2, 2));
}
