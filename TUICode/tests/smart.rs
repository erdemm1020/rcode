//! Automatic indentation and closing of brackets and quotes.
use rcode::text::{Document, Motion, Rules};

/// `|` marks the cursor.
fn doc(marked: &str, rules: Rules) -> Document {
    let at = marked.chars().position(|c| c == '|').unwrap();
    let mut d = Document::new(&marked.replacen('|', "", 1));
    d.rules = rules;
    d.set_cursor(at, false);
    d
}

fn code() -> Rules {
    Rules::new(&["()", "[]", "{}", "\"\"", "''"], "{([", Some("//"))
}

fn shown(d: &Document) -> String {
    let mut text: Vec<char> = d.text().chars().collect();
    text.insert(d.cursor(), '|');
    text.into_iter().collect()
}

fn typed(before: &str, keys: &str) -> String {
    let mut d = doc(before, code());
    keys.chars().for_each(|c| match c {
        '\n' => d.newline(),
        '\u{8}' => d.backspace(),
        c => d.type_char(c),
    });
    shown(&d)
}

#[test]
fn opening_adds_the_closing_character() {
    assert_eq!(typed("|", "{"), "{|}");
    assert_eq!(typed("f|", "("), "f(|)");
    assert_eq!(typed("let s = |;", "\""), "let s = \"|\";");
    assert_eq!(typed("a[|]", "["), "a[[|]]");
}

#[test]
fn nothing_is_added_where_it_would_get_in_the_way() {
    assert_eq!(typed("|word", "("), "(|word");
    assert_eq!(typed("don|", "'"), "don'|");
    // Closing a string that is already open.
    assert_eq!(typed("\"a b |", "\""), "\"a b \"|");
}

#[test]
fn typing_the_closing_character_steps_over_the_added_one() {
    assert_eq!(typed("|", "()"), "()|");
    assert_eq!(typed("|", "f(\"x\")"), "f(\"x\")|");
    // One the user wrote is not skipped.
    assert_eq!(typed("(|)", ")"), "()|)");
}

#[test]
fn erasing_an_empty_added_pair_removes_both() {
    assert_eq!(typed("a|", "(\u{8}"), "a|");
    assert_eq!(typed("(|)", "\u{8}"), "|)", "only for pairs added by the editor");
    assert_eq!(typed("|", "(x\u{8}"), "(|)");
}

#[test]
fn a_selection_is_surrounded() {
    let mut d = doc("say |hello!", code());
    d.set_cursor(9, true);
    d.type_char('(');
    assert_eq!(d.text(), "say (hello)!");
    assert_eq!(d.selected_text().as_deref(), Some("hello"));
    d.undo();
    assert_eq!(d.text(), "say hello!");
}

#[test]
fn a_pair_is_one_undo_step() {
    let mut d = doc("|", code());
    d.type_char('{');
    d.undo();
    assert_eq!(d.text(), "");
}

#[test]
fn enter_indents_after_an_opening_bracket() {
    assert_eq!(typed("fn a() {|", "\n"), "fn a() {\n    |");
    assert_eq!(typed("    x = [|", "\n"), "    x = [\n        |");
    assert_eq!(typed("a {  // why|", "\n"), "a {  // why\n    |");
    assert_eq!(typed("u = \"//\"; v {|", "\n"), "u = \"//\"; v {\n    |");
    // Brackets in strings or comments do not count.
    assert_eq!(typed("s = \"{\"|", "\n"), "s = \"{\"\n|");
    assert_eq!(typed("x // {|", "\n"), "x // {\n|");
}

#[test]
fn enter_between_brackets_opens_a_block() {
    assert_eq!(typed("fn a() |", "{\n"), "fn a() {\n    |\n}");
    assert_eq!(typed("  f(|)", "\n"), "  f(\n      |\n  )");
}

#[test]
fn a_closing_bracket_returns_to_the_level_of_its_opening() {
    assert_eq!(typed("a {\n    b {\n        c\n        |", "}"), "a {\n    b {\n        c\n    }|");
    assert_eq!(typed("a {\n    x\n    |", "}"), "a {\n    x\n}|");
    // After text, it stays where it is.
    assert_eq!(typed("a {\n    x |", "}"), "a {\n    x }|");
}

#[test]
fn languages_choose_what_indents() {
    let python = Rules::new(&["()", "{}"], "{([:", Some("#"));
    let mut d = doc("def f(x):  # note|", python);
    d.newline();
    assert_eq!(shown(&d), "def f(x):  # note\n    |");
    let mut d = doc("a {|", Rules::default());
    d.type_char('(');
    d.newline();
    assert_eq!(shown(&d), "a {(\n|", "without rules, only the indentation is kept");
}

#[test]
fn both_features_can_be_turned_off() {
    let mut rules = code();
    (rules.auto_close, rules.auto_indent) = (false, false);
    let mut d = doc("  a |", rules);
    d.type_char('{');
    d.newline();
    assert_eq!(shown(&d), "  a {\n  |");
}

#[test]
fn tabs_and_crlf_are_respected() {
    let mut d = doc("a\r\n\tb {|}", code());
    d.insert_spaces = false;
    d.newline();
    assert_eq!(d.text(), "a\r\n\tb {\r\n\t\t\r\n\t}");
    d.move_cursor(Motion::Left, false);
}
