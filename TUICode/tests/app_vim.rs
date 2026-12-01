//! Vim controls, driven through the application like a user would.
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use rcode::vim::Mode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, path::PathBuf};

fn file(content: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-vim-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("f.txt");
    fs::write(&path, content).unwrap();
    path
}

fn config() -> Config {
    Config::parse("[editor]\ncontrols = \"vim\"").unwrap()
}

/// An editor on a text where `|` marks the cursor.
fn on(marked: &str) -> (App, PathBuf) {
    let at = marked.chars().position(|c| c == '|').expect("a cursor mark");
    let path = file(&marked.replacen('|', "", 1));
    let mut app = App::new(config(), Clipboard::internal());
    app.open_args(&[FileArg { path: path.clone(), line: None, column: None }]);
    let (line, col) = app.doc().line_col(at);
    app.doc_goto(line + 1, col + 1);
    (app, path)
}

/// Keys in Vim notation: `<Esc>`, `<CR>`, `<BS>`, `<C-r>`.
fn feed(app: &mut App, keys: &str) {
    let mut rest = keys;
    while let Some(c) = rest.chars().next() {
        let named = rest.starts_with('<').then(|| rest.find('>')).flatten().and_then(|end| {
            let key = match &rest[1..end] {
                "Esc" => (KeyCode::Esc, M::NONE),
                "CR" => (KeyCode::Enter, M::NONE),
                "BS" => (KeyCode::Backspace, M::NONE),
                name => (KeyCode::Char(name.strip_prefix("C-")?.chars().next()?), M::CONTROL),
            };
            Some((key, end + 1))
        });
        let ((code, mods), length) = named.unwrap_or(((KeyCode::Char(c), M::NONE), c.len_utf8()));
        app.handle(Event::Key(KeyEvent::new(code, mods)));
        rest = &rest[length..];
    }
}

fn shown(app: &App) -> String {
    let mut text: Vec<char> = app.doc().text().chars().collect();
    text.insert(app.doc().cursor(), '|');
    text.into_iter().collect()
}

#[track_caller]
fn check(before: &str, keys: &str, after: &str) {
    let (mut app, _) = on(before);
    feed(&mut app, keys);
    assert_eq!(shown(&app), after, "{before:?} then {keys:?}");
}

#[test]
fn it_starts_in_normal_mode_where_letters_are_commands() {
    let (mut app, _) = on("|abc");
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
    feed(&mut app, "z");
    assert_eq!(app.doc().text(), "abc");
    assert_eq!(App::new(Config::default(), Clipboard::internal()).vim_mode(), None);
}

#[test]
fn moving_inside_a_line() {
    check("|hello", "l", "h|ello");
    check("|hello", "9l", "hell|o");
    check("h|ello", "h", "|hello");
    check("|ab\ncd", "h", "|ab\ncd");
    check("he|llo world", "$", "hello worl|d");
    check("  fo|o", "0", "|  foo");
    check("  fo|o", "^", "  |foo");
}

#[test]
fn moving_by_words() {
    check("|foo.bar baz", "w", "foo|.bar baz");
    check("|foo.bar baz", "W", "foo.bar |baz");
    check("|one two three", "2w", "one two |three");
    check("|one two", "e", "on|e two");
    check("one tw|o", "b", "one |two");
    check("one |two", "b", "|one two");
    check("one|\ntwo", "w", "one\n|two");
    check("|a\n\nb", "w", "a\n|\nb");
}

#[test]
fn moving_by_lines_keeps_the_column() {
    check("abcd|ef\nx\nabcdef", "j", "abcdef\n|x\nabcdef");
    check("abcd|ef\nx\nabcdef", "jj", "abcdef\nx\nabcd|ef");
    check("abcd|ef\nx\nabcdef", "jjkk", "abcd|ef\nx\nabcdef");
    check("one\n  two\nthr|ee", "gg", "|one\n  two\nthree");
    check("|one\n  two\nthree", "G", "one\n  two\n|three");
    check("|one\n  two\nthree", "2G", "one\n  |two\nthree");
    check("|a\nb\n\nc", "}", "a\nb\n|\nc");
    check("a\nb\n\n|c", "{", "a\nb\n|\nc");
}

#[test]
fn finding_characters_and_brackets() {
    check("|a.b.c", "f.", "a|.b.c");
    check("|a.b.c", "f.;", "a.b|.c");
    check("|a.b.c", "f.;,", "a|.b.c");
    check("|a.b.c", "tc", "a.b|.c");
    check("a.b.|c", "Fa", "|a.b.c");
    check("|f(a[1]) x", "%", "f(a[1]|) x");
    check("f(a[1]|) x", "%", "f|(a[1]) x");
}

#[test]
fn deleting_with_motions() {
    check("|one two three", "dw", "|two three");
    check("|one two three", "d2w", "|three");
    check("|one two three", "2dw", "|three");
    check("one |two\nx", "dw", "one| \nx");
    check("one |two three", "d$", "one| ");
    check("one |two three", "D", "one| ");
    check("one tw|o", "db", "one |o");
    check("a|bcxd", "dfx", "a|d");
    check("|abc", "x", "|bc");
    check("a|bcd", "3x", "|a");
    check("ab|c", "X", "a|c");
    check("a\n|b\nc\nd", "dj", "a\n|d");
    check("|a\nb\nc", "dG", "|");
}

#[test]
fn whole_lines() {
    check("a\n  b|b\nc", "dd", "a\n|c");
    check("|a\nb\nc", "2dd", "|c");
    check("a\n|b", "dd", "|a");
    check("    ol|d\nz", "ccnew<Esc>", "    ne|w\nz");
    check("a\n|b\nc", "yyp", "a\nb\n|b\nc");
    check("a\n|b", "yyP", "a\n|b\nb");
    check("|a\n    b", "J", "a| b");
}

#[test]
fn changing_and_replacing() {
    check("|one two", "cwsix<Esc>", "si|x two");
    check("one t|wo three", "ciw2<Esc>", "one |2 three");
    check("one t|wo three", "daw", "one |three");
    check("f(a, |b) x", "di(", "f(|) x");
    check("f(a, |b) x", "ci{z<Esc>", "f(a, |b) x");
    check("{ a: [1, |2] }", "da[", "{ a: | }");
    check("say \"h|i\" ok", "ci\"yo<Esc>", "say \"y|o\" ok");
    check("one |two", "C!<Esc>", "one |!");
    check("|abc", "sZ<Esc>", "|Zbc");
    check("|abc", "rZ", "|Zbc");
    check("|abc", "3rz", "zz|z");
    check("|aBc", "3~", "Ab|C");
}

#[test]
fn inserting_text() {
    check("a|c", "ib<Esc>", "a|bc");
    check("|ac", "ab<Esc>", "a|bc");
    check("  x|y", "I-<Esc>", "  |-xy");
    check("|ab", "Ac<Esc>", "ab|c");
    check("  a|b\nz", "onew<Esc>", "  ab\n  ne|w\nz");
    check("  a|b\nz", "Onew<Esc>", "  ne|w\n  ab\nz");
    check("|ab", "A<BS><Esc>", "|a");
}

#[test]
fn one_insertion_is_one_undo_step() {
    check("|x", "ihello world <Esc>u", "|x");
    check("|x", "ihello world <Esc>u<C-r>", "|hello world x");
    check("|one two", "cwfirst thing<Esc>u", "|one two");
    check("|a b c", "dwdwu", "|b c");
}

#[test]
fn yanking_and_putting() {
    check("|one two", "yw$p", "one twoone| ");
    check("one |two", "yiwP", "one tw|otwo");
    check("|abc", "xp", "b|ac");
    check("|ab", "yl3p", "aaa|ab");
    let (mut app, _) = on("|word rest");
    feed(&mut app, "yiw\"+p");
    assert!(app.doc().text().starts_with("wwordord"), "yanking fills the clipboard");
}

#[test]
fn indenting_lines() {
    check("|a\nb", ">>", "    |a\nb");
    check("|a\nb\nc", "2>>", "    |a\n    b\nc");
    check("    |a", "<<", "|a");
    check("|a\nb\nc", ">j", "    |a\n    b\nc");
}

#[test]
fn visual_selections() {
    check("|abcdef", "vlld", "|def");
    check("ab|cdef", "vhhd", "|def");
    check("a\n|b\nc\nd", "Vjd", "a\n|d");
    check("one |two three", "viwU", "one |TWO three");
    check("|ab CD", "v$~", "|AB cd");
    check("one |two", "viw<Esc>", "one tw|o");
    check("one t|wo three", "viwd", "one | three");
    check("|ab cd", "vey$p", "ab cda|b");
    check("|a\nb", "Vj>", "    |a\n    b");
    check("|abc", "vlcZ<Esc>", "|Zc");
    let (mut app, _) = on("|abc");
    feed(&mut app, "vl");
    assert_eq!(app.vim_mode(), Some(Mode::Visual));
    feed(&mut app, "<Esc>");
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
}

#[test]
fn the_dot_repeats_the_last_change() {
    check("|one two three", "dw.", "|three");
    check("|aa bb", "ciwX<Esc>w.", "X |X");
    check("|a\nb", "A;<Esc>j.", "a;\nb|;");
    check("|abcd", "x..", "|d");
    check("|a\nb\nc", "dd.", "|c");
}

#[test]
fn an_escape_forgets_what_was_started() {
    check("|one two", "d<Esc>w", "one |two");
    check("|abcdef", "3<Esc>l", "a|bcdef");
    check("|abc", "dqx", "|bc");
}

#[test]
fn searching() {
    check("|one two one", "/two<CR>", "one |two one");
    check("|x a x a x", "/a<CR>n", "x a x |a x");
    check("|x a x a x", "/a<CR>nN", "x |a x a x");
    check("|x a x a x", "?a<CR>", "x a x |a x");
    check("|one two one", "*", "one two |one");
    check("one two |one", "#", "|one two one");
    check("|abc", "/zz<CR>", "|abc");
    check("a|bc", "/c<Esc>", "a|bc");
}

#[test]
fn commands_save_quit_and_substitute() {
    let (mut app, path) = on("|foo foo\nfoo");
    feed(&mut app, ":s/foo/bar/<CR>");
    assert_eq!(app.doc().text(), "bar foo\nfoo");
    feed(&mut app, ":%s/foo/baz/g<CR>");
    assert_eq!(app.doc().text(), "bar baz\nbaz");
    feed(&mut app, ":%s#BAZ#q#gi<CR>");
    assert_eq!(app.doc().text(), "bar q\nq");
    feed(&mut app, ":2<CR>");
    assert_eq!(app.doc().line_col(app.doc().cursor()).0, 1);
    feed(&mut app, ":q<CR>");
    assert!(!app.should_quit() && app.status().contains('!'), "{}", app.status());
    feed(&mut app, ":w<CR>");
    assert_eq!(fs::read_to_string(&path).unwrap(), "bar q\nq");
    feed(&mut app, ":nonsense<CR>");
    assert!(app.status().contains("nonsense"));
    feed(&mut app, ":q<CR>");
    assert!(app.should_quit());
}

#[test]
fn more_commands() {
    let (mut app, path) = on("|a");
    feed(&mut app, "iX<Esc>:wq<CR>");
    assert_eq!(fs::read_to_string(&path).unwrap(), "Xa");
    assert!(app.should_quit());
    let (mut app, path) = on("|a");
    feed(&mut app, "iX<Esc>:q!<CR>");
    assert!(app.should_quit());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a");
    let (mut app, path) = on("|a");
    let other = path.with_file_name("g.txt");
    feed(&mut app, &format!(":e {}<CR>iz<Esc>", other.display()));
    assert_eq!((app.tab_count(), app.doc().text().as_str()), (2, "z"));
    feed(&mut app, ":bp<CR>");
    assert_eq!(app.doc().path(), Some(path.as_path()));
    feed(&mut app, ":vs<CR>");
    assert_eq!(app.workspace().pane_ids().len(), 2);
    feed(&mut app, ":qa<CR>");
    assert!(!app.should_quit());
    feed(&mut app, ":wa<CR>:qa<CR>");
    assert!(app.should_quit());
}

#[test]
fn windows_are_handled_with_ctrl_w() {
    let (mut app, _) = on("|a");
    feed(&mut app, "<C-w>v");
    assert_eq!(app.workspace().pane_ids().len(), 2);
    let second = app.workspace().active_pane();
    feed(&mut app, "<C-w>h");
    assert_ne!(app.workspace().active_pane(), second);
    feed(&mut app, "<C-w>q");
    assert_eq!(app.workspace().pane_ids().len(), 1);
}

#[test]
fn editor_shortcuts_still_work() {
    let (mut app, path) = on("|a");
    feed(&mut app, "iX<Esc><C-s>");
    assert_eq!(fs::read_to_string(&path).unwrap(), "Xa");
    app.handle(Event::Key(KeyEvent::new(KeyCode::F(1), M::NONE)));
    assert!(app.palette().is_some());
    feed(&mut app, "jk");
    assert_eq!(app.palette().unwrap().query.text, "jk", "lists take plain text");
}

#[test]
fn the_status_bar_tells_the_mode() {
    let (mut app, _) = on("|abc");
    let status = |app: &mut App| {
        let mut terminal = Terminal::new(TestBackend::new(80, 6)).unwrap();
        terminal.draw(|f| ui::draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..80).map(|x| buffer[(x, 5)].symbol()).collect::<String>()
    };
    assert!(status(&mut app).contains("NORMAL"));
    feed(&mut app, "i");
    assert!(status(&mut app).contains("INSERTION"));
    assert!(!app.block_cursor());
    feed(&mut app, "<Esc>V");
    assert!(status(&mut app).contains("VISUEL LIGNE") && app.block_cursor());
    feed(&mut app, "<Esc>2d");
    assert!(status(&mut app).contains("2d"));
}

#[test]
fn the_mouse_selects_and_clicks_stay_on_the_text() {
    let (mut app, _) = on("|abcdef\nx");
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal.draw(|f| ui::draw(f, &mut app)).unwrap();
    let mouse = |app: &mut App, kind, column, row| {
        app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: M::NONE }));
    };
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, 1);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 30, 1);
    assert_eq!(app.doc().cursor(), 5, "on the last character, not past it");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 5, 1);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 8, 1);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 8, 1);
    assert_eq!(app.vim_mode(), Some(Mode::Visual));
    feed(&mut app, "d");
    assert_eq!(app.doc().text(), "def\nx");
}

#[test]
fn the_explorer_moves_with_vim_letters() {
    let path = file("a");
    let dir = path.parent().unwrap();
    fs::write(dir.join("g.txt"), "g").unwrap();
    let mut app = App::new(config(), Clipboard::internal());
    app.open_args(&[FileArg { path: dir.into(), line: None, column: None }]);
    feed(&mut app, "jj");
    assert_eq!(app.explorer().unwrap().selected().name, "g.txt");
    feed(&mut app, "k<CR>");
    assert_eq!(app.doc().text(), "a");
    assert_eq!(app.vim_mode(), Some(Mode::Normal));
}

#[test]
fn user_vim_bindings() {
    let c = "[editor]\ncontrols = \"vim\"\n[vim_keys]\n\"space\" = \"palette\"";
    let mut app = App::new(Config::parse(c).unwrap(), Clipboard::internal());
    feed(&mut app, " ");
    assert!(app.palette().is_some());
}
