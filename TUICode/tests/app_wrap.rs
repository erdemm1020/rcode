//! Long lines folded to the width of their pane.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::App;
use rcode::clipboard::Clipboard;
use rcode::config::Config;

const WIDTH: u16 = 24;
const HEIGHT: u16 = 8;

fn start(text: &str, wrap: bool) -> App {
    let mut config = Config::default();
    config.editor.word_wrap = wrap;
    let mut app = App::new(config, Clipboard::internal());
    app.open_args(&[]);
    app.dispatch(Action::InsertText(text.into()));
    app.dispatch(Action::PlaceCursor { pos: 0, extend: false });
    screen(&mut app);
    app
}

fn screen(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|f| rcode::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..HEIGHT).map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

fn key(app: &mut App, code: KeyCode, modifiers: M) {
    app.handle(Event::Key(KeyEvent::new(code, modifiers)));
    screen(app);
}

/// The row of the screen holding `text`, and the column where it starts.
#[track_caller]
fn find(app: &mut App, text: &str) -> (u16, u16) {
    let lines = screen(app);
    let found = lines.iter().enumerate().find_map(|(y, line)| {
        let byte = line.find(text)?;
        Some((line[..byte].chars().count() as u16, y as u16))
    });
    found.unwrap_or_else(|| panic!("{text:?} not shown:\n{}", lines.join("\n")))
}

const LONG: &str = "one two three four five six seven eight nine ten\nlast";

#[test]
fn a_long_line_continues_below() {
    let mut app = start(LONG, true);
    let (x, y) = find(&mut app, "one");
    let (x_ten, y_ten) = find(&mut app, "ten");
    assert!(y_ten > y);
    let (x_last, y_last) = find(&mut app, "last");
    assert_eq!(x_last, x);
    assert_eq!(y_last, y_ten + 1);
    assert!(x_ten >= x);
    // Only the first row of a line is numbered.
    let lines = screen(&mut app);
    assert!(lines[usize::from(y + 1)].chars().take(x.into()).all(|c| c == ' '), "{lines:?}");
}

#[test]
fn without_wrapping_the_line_is_cut_and_alt_z_changes_that() {
    let mut app = start(LONG, false);
    assert!(!screen(&mut app).join("").contains("ten"));
    key(&mut app, KeyCode::Char('z'), M::ALT);
    find(&mut app, "ten");
    key(&mut app, KeyCode::Char('z'), M::ALT);
    assert!(!screen(&mut app).join("").contains("ten"));
}

#[test]
fn down_goes_to_the_next_row() {
    let mut app = start(LONG, true);
    let (_, first) = find(&mut app, "one");
    key(&mut app, KeyCode::Down, M::NONE);
    assert!(app.doc().cursor() > 0 && app.doc().cursor() < 30, "{}", app.doc().cursor());
    assert_eq!(app.doc().line_of(app.doc().cursor()), 0);
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal.draw(|f| rcode::ui::draw(f, &mut app)).unwrap();
    assert_eq!(terminal.get_cursor_position().unwrap().y, first + 1);
}

#[test]
fn a_click_on_a_continuation_lands_there() {
    let mut app = start(LONG, true);
    let (x, y) = find(&mut app, "nine");
    app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: M::NONE,
    }));
    assert_eq!(app.doc().cursor(), LONG.find("nine").unwrap());
}

#[test]
fn the_view_follows_the_cursor_inside_one_long_line() {
    let words: Vec<String> = (0..60).map(|i| format!("w{i}")).collect();
    let mut app = start(&words.join(" "), true);
    key(&mut app, KeyCode::End, M::NONE);
    find(&mut app, "w59");
    assert!(!screen(&mut app).join("").contains("w0 "));
    // The wheel goes back up, row by row.
    for _ in 0..30 {
        app.handle(Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 10,
            row: 3,
            modifiers: M::NONE,
        }));
    }
    find(&mut app, "w0 ");
}
