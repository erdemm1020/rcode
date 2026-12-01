use rcode::text::{Document, search};

#[test]
fn find_next_wraps_around() {
    let d = Document::new("abc abc");
    assert_eq!(search::find_next(d.rope(), "abc", 1, true), Some(4..7));
    assert_eq!(search::find_next(d.rope(), "abc", 5, true), Some(0..3));
    assert_eq!(search::find_next(d.rope(), "zz", 0, true), None);
    assert_eq!(search::find_next(d.rope(), "", 0, true), None);
}

#[test]
fn find_prev_wraps_around() {
    let d = Document::new("abc abc");
    assert_eq!(search::find_prev(d.rope(), "abc", 4, true), Some(0..3));
    assert_eq!(search::find_prev(d.rope(), "abc", 0, true), Some(4..7));
}

#[test]
fn case_folding_keeps_char_positions() {
    let d = Document::new("É İ Été");
    assert_eq!(search::find_all(d.rope(), "été", false), vec![4]);
    assert!(search::find_all(d.rope(), "été", true).is_empty());
}

#[test]
fn matches_do_not_overlap() {
    let d = Document::new("aaaaa");
    assert_eq!(search::find_all(d.rope(), "aa", true), vec![0, 2]);
    // partial match followed by a real one
    let d = Document::new("aaab");
    assert_eq!(search::find_all(d.rope(), "aab", true), vec![1]);
}

#[test]
fn replace_all_is_a_single_undo_step() {
    let mut d = Document::new("x.x.x");
    assert_eq!(d.replace_all("x", "yy", true), 3);
    assert_eq!(d.text(), "yy.yy.yy");
    d.undo();
    assert_eq!(d.text(), "x.x.x");
}

#[test]
fn replace_all_never_leaves_the_cursor_inside_a_crlf() {
    let mut d = Document::new("xxab\r\n");
    d.set_cursor(3, false);
    d.replace_all("xx", "", true);
    assert_eq!(d.cursor(), 2);
}
