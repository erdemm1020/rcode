//! Cutting a line into rows, and moving among them.
use rcode::text::Document;
use rcode::text::wrap::rows;

fn columns(line: &str, room: usize) -> Vec<usize> {
    rows(line, room, 4).iter().map(|r| r.col).collect()
}

#[test]
fn a_cut_falls_after_a_blank() {
    assert_eq!(columns("alpha beta gamma", 12), [0, 11]);
    assert_eq!(columns("alpha beta gamma", 8), [0, 6, 11]);
    assert_eq!(columns("", 8), [0]);
    assert_eq!(columns("short", 8), [0]);
}

#[test]
fn a_long_word_is_cut_anywhere() {
    assert_eq!(columns("abcdefghij", 4), [0, 4, 8]);
    assert_eq!(columns("ab cdefghij", 4), [0, 3, 7]);
    // A wide character does not fit in what is left of a row.
    assert_eq!(columns("abc漢字", 4), [0, 3]);
}

#[test]
fn up_and_down_move_by_rows() {
    let mut doc = Document::new("alpha beta gamma\nxy");
    doc.wrap = Some(8);
    doc.set_cursor(2, false);
    let mut seen = Vec::new();
    for _ in 0..3 {
        doc.move_cursor(rcode::text::Motion::Down, false);
        seen.push(doc.cursor());
    }
    // `beta`, `gamma`, then the next line, all at the third column.
    assert_eq!(seen, [8, 13, 19]);
    doc.move_cursor(rcode::text::Motion::Up, false);
    assert_eq!(doc.cursor(), 13);
}

#[test]
fn rows_are_walked_across_lines() {
    let doc = Document::new("alpha beta gamma\nxy\n");
    assert_eq!(doc.visual_row(13, 8), (0, 2, 2));
    assert_eq!(doc.step_rows((0, 0), 3, 8), (1, 0));
    assert_eq!(doc.step_rows((1, 0), -1, 8), (0, 2));
    assert_eq!(doc.step_rows((0, 1), -9, 8), (0, 0));
    assert_eq!(doc.step_rows((0, 0), 99, 8), (2, 0));
}
