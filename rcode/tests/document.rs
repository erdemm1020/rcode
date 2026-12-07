use rcode::text::{Document, Motion};

fn doc(text: &str, cursor: usize) -> Document {
    let mut d = Document::new(text);
    d.set_cursor(cursor, false);
    d
}

fn typed(d: &mut Document, s: &str) {
    s.chars().for_each(|c| d.insert_char(c));
}

#[test]
fn typing_inserts_and_undo_groups_a_word() {
    let mut d = Document::new("");
    typed(&mut d, "hello world");
    assert!(d.undo());
    assert_eq!(d.text(), "hello ");
    assert!(d.undo());
    assert_eq!(d.text(), "");
    assert!(!d.undo());
    assert!(d.redo());
    assert_eq!((d.text().as_str(), d.cursor()), ("hello ", 6));
}

#[test]
fn moving_the_cursor_breaks_the_undo_group() {
    let mut d = Document::new("");
    typed(&mut d, "ab");
    d.move_cursor(Motion::Left, false);
    typed(&mut d, "X");
    d.undo();
    assert_eq!(d.text(), "ab");
}

#[test]
fn new_edit_clears_redo() {
    let mut d = Document::new("");
    typed(&mut d, "a");
    d.undo();
    typed(&mut d, "b");
    assert!(!d.redo());
}

#[test]
fn modified_flag_follows_the_saved_state() {
    let mut d = Document::new("");
    assert!(!d.is_modified());
    typed(&mut d, "a");
    d.mark_saved();
    typed(&mut d, "b");
    assert!(d.is_modified());
    d.undo();
    assert!(!d.is_modified());
    assert_eq!(d.text(), "a");
}

#[test]
fn typing_over_a_selection_replaces_it_in_one_step() {
    let mut d = doc("abcd", 1);
    d.set_cursor(3, true);
    assert_eq!(d.selected_text().as_deref(), Some("bc"));
    d.insert_char('Z');
    assert_eq!(d.text(), "aZd");
    d.undo();
    assert_eq!(d.text(), "abcd");
    assert_eq!(d.selected_text().as_deref(), Some("bc"));
}

#[test]
fn arrows_collapse_a_selection_to_its_edge() {
    let mut d = doc("abcd", 1);
    d.set_cursor(3, true);
    d.move_cursor(Motion::Left, false);
    assert_eq!((d.cursor(), d.selection()), (1, None));
}

#[test]
fn movement_steps_over_graphemes_and_crlf() {
    let mut d = doc("e\u{301}\r\nx", 0);
    d.move_cursor(Motion::Right, false);
    assert_eq!(d.cursor(), 2);
    d.move_cursor(Motion::Right, false);
    assert_eq!(d.cursor(), 4);
    d.move_cursor(Motion::Left, false);
    assert_eq!(d.cursor(), 2);
    d.delete_forward();
    assert_eq!(d.text(), "e\u{301}x");
}

#[test]
fn vertical_movement_keeps_the_visual_column() {
    let mut d = doc("abcdef\nab\n\tabc", 5);
    d.move_cursor(Motion::Down, false);
    assert_eq!(d.line_col(d.cursor()), (1, 2));
    d.move_cursor(Motion::Down, false);
    // visual column 5 = after the tab (4 cells) and 'a'
    assert_eq!(d.line_col(d.cursor()), (2, 2));
}

#[test]
fn home_toggles_between_indent_and_line_start() {
    let mut d = doc("    foo", 7);
    d.move_cursor(Motion::Home, false);
    assert_eq!(d.cursor(), 4);
    d.move_cursor(Motion::Home, false);
    assert_eq!(d.cursor(), 0);
    d.move_cursor(Motion::End, false);
    assert_eq!(d.cursor(), 7);
}

#[test]
fn word_motions_and_word_delete() {
    let mut d = doc("foo_1 += bar", 0);
    d.move_cursor(Motion::WordRight, false);
    assert_eq!(d.cursor(), 5);
    d.move_cursor(Motion::WordRight, false);
    assert_eq!(d.cursor(), 8);
    d.move_cursor(Motion::DocEnd, false);
    d.delete_word_left();
    assert_eq!(d.text(), "foo_1 += ");
}

#[test]
fn newline_copies_indent_and_uses_the_file_line_ending() {
    let mut d = doc("  a\r\nb", 3);
    d.newline();
    assert_eq!(d.text(), "  a\r\n  \r\nb");
    assert_eq!(d.cursor(), 7);
}

#[test]
fn pasted_text_adopts_the_file_line_ending() {
    let mut d = doc("a\r\n", 0);
    d.insert_text("x\ny\r\nz\r");
    assert_eq!(d.text(), "x\r\ny\r\nz\r\na\r\n");
}

#[test]
fn indent_and_outdent_cover_all_selected_lines() {
    let mut d = doc("a\n\nb\nc", 0);
    d.set_cursor(5, true); // up to column 0 of "c": that line is not included
    d.indent();
    assert_eq!(d.text(), "    a\n\n    b\nc");
    d.outdent();
    assert_eq!(d.text(), "a\n\nb\nc");
    d.undo();
    assert_eq!(d.text(), "    a\n\n    b\nc");
}

#[test]
fn tab_without_selection_pads_to_the_next_stop() {
    let mut d = doc("ab", 2);
    d.indent();
    assert_eq!(d.text(), "ab  ");
    d.insert_spaces = false;
    d.indent();
    assert_eq!(d.text(), "ab  \t");
}

#[test]
fn cut_without_selection_takes_the_whole_line() {
    let mut d = doc("one\ntwo\n", 5);
    assert_eq!(d.copy_text(), "two\n");
    assert_eq!(d.cut(), "two\n");
    assert_eq!(d.text(), "one\n");
}

#[test]
fn word_and_line_selection() {
    let mut d = Document::new("foo bar\nbaz");
    d.select_word(5);
    assert_eq!(d.selected_text().as_deref(), Some("bar"));
    d.select_line(2);
    assert_eq!(d.selected_text().as_deref(), Some("foo bar\n"));
}

#[test]
fn goto_is_one_based_and_clamped() {
    let mut d = Document::new("ab\ncd");
    d.goto(2, 2);
    assert_eq!(d.cursor(), 4);
    d.goto(99, 99);
    assert_eq!(d.cursor(), 5);
    d.goto(0, 0);
    assert_eq!(d.cursor(), 0);
}

#[test]
fn each_view_keeps_its_own_cursor_through_edits() {
    let mut d = Document::new("abc\ndef");
    d.focus_view(1);
    d.set_cursor(5, false);
    d.focus_view(2); // a new view starts where the previous one was
    assert_eq!(d.cursor(), 5);
    d.set_cursor(0, false);
    d.insert_text("XX");
    d.focus_view(1);
    assert_eq!(d.cursor(), 7);
    d.set_cursor(0, false);
    d.set_cursor(3, true);
    d.backspace(); // removes "XXa"; view 2 stood at 2, inside it
    d.focus_view(2);
    assert_eq!(d.cursor(), 0);
    d.undo();
    d.focus_view(1);
    assert!(d.cursor() <= d.rope().len_chars());
}

#[test]
fn several_edits_apply_at_once_and_undo_in_one_step() {
    let mut d = Document::new("abc def");
    let before = d.revision();
    assert!(d.apply_edits(vec![(4..7, "y".into()), (0..3, "XXXX".into())], Some(1)));
    assert_eq!((d.text().as_str(), d.cursor()), ("XXXX y", 4));
    assert_ne!(d.revision(), before);
    d.undo();
    assert_eq!(d.text(), "abc def");
}

#[test]
fn edits_elsewhere_keep_the_cursor_on_its_text_and_overlaps_are_refused() {
    let mut d = doc("abc def", 5);
    assert!(d.apply_edits(vec![(0..0, "// ".into())], None));
    assert_eq!(d.cursor(), 8);
    assert!(!d.apply_edits(vec![(0..4, "a".into()), (2..5, "b".into())], None));
    assert_eq!(d.text(), "// abc def");
}

#[test]
fn the_edit_log_carries_the_new_text_and_utf16_columns() {
    let mut d = doc("é😀x\n", 3);
    d.insert_text("y\nz");
    let edit = &d.take_edits().unwrap()[0];
    assert_eq!((edit.text.as_str(), edit.start, edit.start_utf16), ("y\nz", (0, 7), 4));
    assert_eq!((edit.old_end, edit.old_end_utf16), ((0, 7), 4));
}
