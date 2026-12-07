//! The settings screen and how it writes the configuration file.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::keymap::{Context, Keymap, config_name};
use rcode::settings::set_value;
use rcode::ui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, path::PathBuf};

#[test]
fn a_value_is_changed_without_touching_the_rest() {
    let text = "# mine\n[editor]\ntab_width = 4   # wide\n\n[ui]\ntheme = \"a#b\" # x\n";
    let out = set_value(text, "editor", "tab_width", Some("2"));
    assert_eq!(out, text.replace("tab_width = 4   # wide", "tab_width = 2   # wide"));
    let out = set_value(text, "ui", "theme", Some("\"one-light\""));
    assert!(out.contains("theme = \"one-light\" # x"), "{out}");
}

#[test]
fn missing_keys_and_sections_are_added() {
    let text = "[editor]\ntab_width = 4\n\n[ui]\n";
    let out = set_value(text, "editor", "mouse", Some("false"));
    assert_eq!(out, "[editor]\ntab_width = 4\nmouse = false\n\n[ui]\n");
    let out = set_value("", "git", "enabled", Some("false"));
    assert_eq!(out, "[git]\nenabled = false\n");
    let out = set_value("a = 1", "git", "enabled", Some("true"));
    assert!(out.ends_with("a = 1\n\n[git]\nenabled = true\n"), "{out}");
    // A commented line is not the setting.
    let out = set_value("[keys]\n# \"f9\" = \"x\"\n", "keys", "f9", Some("\"save\""));
    assert!(out.contains("# \"f9\" = \"x\"") && out.contains("\n\"f9\" = \"save\""), "{out}");
}

#[test]
fn quoted_keys_can_be_replaced_and_removed() {
    let text = "[keys]\n\"ctrl+s\" = \"none\"\n\"alt+x\" = \"save\"\n[ui]\nicons = true\n";
    let out = set_value(text, "keys", "ctrl+s", None);
    assert_eq!(out, "[keys]\n\"alt+x\" = \"save\"\n[ui]\nicons = true\n");
    assert_eq!(set_value(text, "keys", "f1", None), text);
}

#[test]
fn key_names_can_be_read_back() {
    use KeyCode::*;
    let cases = [
        (Char('x'), M::ALT, "alt+x"),
        (Char('Z'), M::CONTROL | M::SHIFT, "ctrl+shift+z"),
        (F(7), M::SHIFT, "shift+f7"),
        (PageDown, M::CONTROL, "ctrl+pagedown"),
        (Char(' '), M::CONTROL, "ctrl+space"),
        (Char('+'), M::CONTROL, "ctrl+plus"),
    ];
    for (code, mods, name) in cases {
        let event = KeyEvent::new(code, mods);
        assert_eq!(config_name(event).as_deref(), Some(name));
        let config = Config::parse(&format!("[keys]\n\"{name}\" = \"quit\"")).unwrap();
        let (map, errors) = Keymap::new(&config);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(map.resolve(Context::Editor, event), Some(rcode::action::Action::Quit));
    }
    // Keys needed for typing cannot be taken.
    for code in [Char('a'), Enter, Backspace, Tab, Left] {
        assert_eq!(config_name(KeyEvent::new(code, M::NONE)), None, "{code:?}");
    }
}

fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-set-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

fn start(config: &str) -> (App, PathBuf) {
    let dir = folder();
    let file = dir.join("config.toml");
    if !config.is_empty() {
        fs::write(&file, config).unwrap();
    }
    let (loaded, _) = Config::load(&file);
    let mut app = App::new(loaded, Clipboard::internal());
    app.load_user_files(&dir);
    let sample = dir.join("a.txt");
    fs::write(&sample, "x\n").unwrap();
    app.open_args(&[FileArg { path: sample, line: None, column: None }]);
    (app, file)
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, M::NONE);
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

/// Opens the window and selects the first setting matching `query`.
fn setting(app: &mut App, query: &str) {
    press(app, KeyCode::Esc);
    press(app, KeyCode::Esc);
    press(app, KeyCode::F(1));
    typed(app, "ouvrir la fenêtre");
    press(app, KeyCode::Enter);
    assert!(app.settings().is_some());
    typed(app, "/");
    typed(app, query);
}

/// `label  value` of the selected row.
fn selected(app: &App) -> (String, String) {
    let row = &app.settings_rows()[app.settings().expect("the window is open").row];
    (row.label.clone(), row.value.clone())
}

/// Leaves the search, then the window.
fn close(app: &mut App) {
    press(app, KeyCode::Esc);
    press(app, KeyCode::Esc);
    assert!(app.settings().is_none());
}

fn first_row(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(60, 8)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..60).map(|x| buffer[(x, 1)].symbol()).collect()
}

#[test]
fn a_switch_applies_at_once_and_is_saved() {
    let (mut app, file) = start("# keep me\n[editor]\ntab_width = 3\n");
    assert!(first_row(&mut app).contains("1 x"));
    setting(&mut app, "numéros");
    assert_eq!(selected(&app).1, "oui");
    press(&mut app, KeyCode::Enter);
    assert_eq!(selected(&app).1, "non", "the window stays open and shows the value");
    close(&mut app);
    assert!(first_row(&mut app).starts_with("x "));
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# keep me\n") && text.contains("line_numbers = false"), "{text}");
    assert!(!Config::parse(&text).unwrap().editor.line_numbers);
}

#[test]
fn numbers_and_choices_go_both_ways() {
    let (mut app, file) = start("");
    setting(&mut app, "largeur de tabulation");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(selected(&app).1, "5");
    assert_eq!(app.doc().tab_width, 5, "open documents follow");
    let dark = app.theme().text.bg;
    setting(&mut app, "thème");
    press(&mut app, KeyCode::Right);
    assert_eq!(selected(&app).1, "one-light");
    assert_ne!(app.theme().text.bg, dark);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.theme().text.bg, dark);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("tab_width = 5") && text.contains("theme = \"one-dark\""), "{text}");
}

#[test]
fn the_controls_can_be_switched() {
    let (mut app, _) = start("");
    setting(&mut app, "contrôles");
    press(&mut app, KeyCode::Enter);
    close(&mut app);
    assert!(app.vim_mode().is_some());
    press(&mut app, KeyCode::F(1));
    typed(&mut app, "basculer le mode vim");
    press(&mut app, KeyCode::Enter);
    assert!(app.vim_mode().is_none());
}

#[test]
fn a_shortcut_is_changed_by_pressing_it_and_can_be_restored() {
    let (mut app, file) = start("");
    setting(&mut app, "raccourci fichier : enregistrer");
    assert_eq!(selected(&app), ("Fichier : enregistrer".into(), "Ctrl+S".into()));
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "q");
    assert!(app.status().contains("réservée"), "{}", app.status());
    press(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('x'), M::ALT);
    assert_eq!(selected(&app).1, "Alt+X");
    close(&mut app);
    typed(&mut app, "!");
    key(&mut app, KeyCode::Char('s'), M::CONTROL);
    assert!(app.doc().is_modified(), "the old shortcut is gone");
    key(&mut app, KeyCode::Char('x'), M::ALT);
    assert!(!app.doc().is_modified());
    assert!(fs::read_to_string(&file).unwrap().contains("\"alt+x\" = \"save\""));
    setting(&mut app, "raccourci fichier : enregistrer");
    press(&mut app, KeyCode::Delete);
    assert_eq!(selected(&app).1, "Ctrl+S");
    let text = fs::read_to_string(&file).unwrap();
    assert!(!text.contains("alt+x") && !text.contains("\"none\""), "{text}");
}

#[test]
fn escape_cancels_the_capture() {
    let (mut app, file) = start("");
    setting(&mut app, "raccourci fichier : enregistrer");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app).1, "Ctrl+S");
    assert!(!file.exists());
}

#[test]
fn an_invalid_file_is_never_overwritten() {
    let (mut app, file) = start("[editor\n");
    setting(&mut app, "numéros");
    press(&mut app, KeyCode::Enter);
    assert_eq!(fs::read_to_string(&file).unwrap(), "[editor\n");
    assert!(app.status().contains("invalide"), "{}", app.status());
    assert!(!app.config().editor.line_numbers, "applied for this session");
}

#[test]
fn the_configuration_file_can_be_edited_and_takes_effect_when_saved() {
    let (mut app, file) = start("");
    press(&mut app, KeyCode::F(1));
    typed(&mut app, "fichier de configuration");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.doc().path(), Some(file.as_path()));
    assert!(app.doc().text().contains("[editor]"), "starts from the commented example");
    key(&mut app, KeyCode::Char('r'), M::CONTROL);
    typed(&mut app, "line_numbers = true");
    press(&mut app, KeyCode::Tab);
    typed(&mut app, "line_numbers = false");
    key(&mut app, KeyCode::Char('a'), M::CONTROL);
    key(&mut app, KeyCode::Char('s'), M::CONTROL);
    assert!(!app.config().editor.line_numbers, "{}", app.status());
}

#[test]
fn without_a_configuration_folder_settings_last_for_the_session() {
    let mut app = App::new(Config::default(), Clipboard::internal());
    setting(&mut app, "numéros");
    press(&mut app, KeyCode::Enter);
    assert!(!app.config().editor.line_numbers && !app.status().is_empty());
}

use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn screen(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..30).map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

/// Cell of the first `text` found, `after` another text on the same line.
#[track_caller]
fn locate(app: &mut App, text: &str) -> (u16, u16) {
    let lines = screen(app);
    lines
        .iter()
        .enumerate()
        .find_map(|(y, line)| {
            let at = line.find(text)?;
            Some((line[..at].chars().count() as u16, y as u16))
        })
        .unwrap_or_else(|| panic!("{text:?} not on screen: {lines:#?}"))
}

fn click(app: &mut App, (column, row): (u16, u16)) {
    for kind in [MouseEventKind::Down(MouseButton::Left), MouseEventKind::Up(MouseButton::Left)] {
        app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: M::NONE }));
    }
}

fn open(app: &mut App) {
    key(app, KeyCode::Char(','), M::CONTROL);
    assert!(app.settings().is_some());
}

#[test]
fn the_window_shows_categories_settings_and_help() {
    let (mut app, _) = start("");
    open(&mut app);
    let shown = screen(&mut app).join("\n");
    for text in ["Réglages", "Catégories", "Éditeur", "Apparence", "Raccourcis", "Aide", "fermer"]
    {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    assert!(shown.contains("Contrôles") && shown.contains("‹ classic ›"), "{shown}");
    assert!(shown.contains("● oui") && shown.contains("○ non"), "{shown}");
}

#[test]
fn the_window_is_driven_by_the_keyboard() {
    let (mut app, file) = start("");
    open(&mut app);
    press(&mut app, KeyCode::Tab);
    assert_eq!(selected(&app).0, "Thème");
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), ("Icônes".into(), "oui".into()));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(selected(&app).1, "non");
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(selected(&app).1, "oui", "back to the default");
    assert!(!fs::read_to_string(&file).unwrap().contains("icons"));
    key(&mut app, KeyCode::Tab, M::SHIFT);
    assert_eq!(selected(&app).0, "Contrôles");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(selected(&app), ("Largeur de tabulation".into(), "5".into()));
    typed(&mut app, "q");
    assert!(app.settings().is_none());
    assert_eq!(app.doc().text(), "x\n", "nothing reached the text");
}

#[test]
fn the_search_spans_all_categories() {
    let (mut app, _) = start("");
    open(&mut app);
    typed(&mut app, "/hauteur");
    assert_eq!(selected(&app).0, "Hauteur du panneau");
    // Letters belong to the search, including those of commands.
    typed(&mut app, " q");
    assert!(app.settings().is_some());
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app).0, "Contrôles", "back to the category");
    press(&mut app, KeyCode::Esc);
    assert!(app.settings().is_none());
}

#[test]
fn the_window_is_driven_by_the_mouse() {
    let (mut app, _) = start("");
    open(&mut app);
    let at = locate(&mut app, "Apparence");
    click(&mut app, at);
    assert_eq!(selected(&app).0, "Thème");
    let (_, y) = locate(&mut app, "Icônes");
    let (x, _) = locate(&mut app, "● oui");
    click(&mut app, (x, y));
    assert_eq!(selected(&app), ("Icônes".into(), "non".into()));
    let at = locate(&mut app, "Éditeur");
    click(&mut app, at);
    let (_, y) = locate(&mut app, "Largeur de tabulation");
    let line = screen(&mut app)[usize::from(y)].clone();
    let column = |symbol| line.chars().position(|c| c == symbol).unwrap() as u16;
    click(&mut app, (column('›'), y));
    click(&mut app, (column('›'), y));
    click(&mut app, (column('‹'), y));
    assert_eq!(selected(&app).1, "5");
    // A click on the name only selects.
    let at = locate(&mut app, "Numéros de ligne");
    click(&mut app, at);
    assert_eq!(selected(&app), ("Numéros de ligne".into(), "oui".into()));
    let at = locate(&mut app, "[×]");
    click(&mut app, (at.0 + 1, at.1));
    assert!(app.settings().is_none());
}

#[test]
fn a_small_screen_still_scrolls_to_the_selection() {
    let (mut app, _) = start("");
    open(&mut app);
    typed(&mut app, "8");
    for _ in 0..30 {
        press(&mut app, KeyCode::Down);
    }
    let name = selected(&app).0;
    let mut terminal = Terminal::new(TestBackend::new(60, 14)).unwrap();
    terminal.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    let all: String = buffer.content.iter().map(|c| c.symbol()).collect();
    let start: String = name.chars().take(20).collect();
    assert!(all.contains(&start), "{name}: {all}");
}

#[test]
fn long_names_and_narrow_screens_stay_readable() {
    let (mut app, _) = start("");
    open(&mut app);
    typed(&mut app, "8");
    let mut terminal = Terminal::new(TestBackend::new(62, 16)).unwrap();
    terminal.draw(|f| ui::draw(f, &mut app)).unwrap();
    let buffer = terminal.backend().buffer();
    let lines: Vec<String> =
        (0..16).map(|y| (0..62).map(|x| buffer[(x, y)].symbol()).collect()).collect();
    assert!(lines.iter().any(|l| l.contains("… Ctrl+N")), "{lines:#?}");
    assert!(lines.iter().any(|l| l.contains("q fermer")), "{lines:#?}");
}

#[test]
fn command_stays_shown_and_can_be_captured() {
    let (mut app, file) = start("");
    app.set_command_key(true);
    setting(&mut app, "raccourci fichier : enregistrer");
    assert_eq!(selected(&app).1, "Cmd+S");
    press(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('i'), M::SUPER);
    // The configuration was applied again: Command is still the key to show.
    assert_eq!(selected(&app).1, "Cmd+I");
    assert_eq!(app.keymap().shortcut(&rcode::action::Action::Open).as_deref(), Some("Cmd+O"));
    assert!(fs::read_to_string(&file).unwrap().contains("\"cmd+i\" = \"save\""));
    close(&mut app);
    typed(&mut app, "!");
    key(&mut app, KeyCode::Char('s'), M::SUPER);
    key(&mut app, KeyCode::Char('s'), M::CONTROL);
    assert!(app.doc().is_modified(), "the former keys are gone");
    key(&mut app, KeyCode::Char('i'), M::SUPER);
    assert!(!app.doc().is_modified());
}
