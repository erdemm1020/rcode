use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers as M};
use rcode::action::Action;
use rcode::config::Config;
use rcode::keymap::{Context, Keymap};
use rcode::text::Motion;

fn press(map: &Keymap, ctx: Context, code: KeyCode, mods: M) -> Option<Action> {
    map.resolve(ctx, KeyEvent::new(code, mods))
}

fn editor(code: KeyCode, mods: M) -> Option<Action> {
    press(&Keymap::new(&Config::default()).0, Context::Editor, code, mods)
}

#[test]
fn partial_config_keeps_the_defaults() {
    let c = Config::parse("[editor]\ntab_width = 2").unwrap();
    assert_eq!(c.editor.tab_width, 2);
    assert!(c.editor.insert_spaces && c.editor.line_numbers && c.editor.mouse);
}

#[test]
fn config_mistakes_are_reported() {
    assert!(Config::parse("[editor]\ntab_widht = 2").is_err());
    assert!(Config::parse("[editor]\ntab_width = 0").is_err());
    assert!(Config::parse("[editor").is_err());
}

#[test]
fn the_example_config_matches_the_defaults() {
    let c = Config::parse(include_str!("../config.example.toml")).unwrap();
    assert_eq!(c, Config::default());
}

#[test]
fn default_bindings() {
    use KeyCode::*;
    assert_eq!(editor(Char('s'), M::CONTROL), Some(Action::Save));
    assert_eq!(editor(Left, M::SHIFT), Some(Action::Select(Motion::Left)));
    assert_eq!(editor(BackTab, M::SHIFT), Some(Action::Outdent));
    assert_eq!(editor(Home, M::CONTROL | M::SHIFT), Some(Action::Select(Motion::DocStart)));
}

#[test]
fn shifted_letters_are_recognised_however_the_terminal_sends_them() {
    let both = M::CONTROL | M::SHIFT;
    assert_eq!(editor(KeyCode::Char('Z'), both), Some(Action::Redo));
    assert_eq!(editor(KeyCode::Char('z'), both), Some(Action::Redo));
    assert_eq!(editor(KeyCode::Char('Z'), M::CONTROL), Some(Action::Redo));
}

#[test]
fn text_input_including_altgr() {
    use KeyCode::Char;
    assert_eq!(editor(Char('A'), M::SHIFT), Some(Action::InsertChar('A')));
    assert_eq!(editor(Char('{'), M::CONTROL | M::ALT), Some(Action::InsertChar('{')));
    assert_eq!(editor(Char('l'), M::CONTROL), None);
    assert_eq!(editor(Char('q'), M::ALT), None);
}

#[test]
fn user_bindings_override_and_unbind() {
    let c = Config::parse("[keys]\n\"ctrl+s\" = \"quit\"\n\"ctrl+q\" = \"none\"").unwrap();
    let (map, errors) = Keymap::new(&c);
    assert!(errors.is_empty());
    let ctrl = |ch| press(&map, Context::Editor, KeyCode::Char(ch), M::CONTROL);
    assert_eq!((ctrl('s'), ctrl('q')), (Some(Action::Quit), None));
}

#[test]
fn bad_bindings_are_listed_and_the_rest_still_applies() {
    let c = Config::parse("[keys]\n\"hyper+s\" = \"save\"\n\"f9\" = \"fly\"\n\"f10\" = \"save\"")
        .unwrap();
    let (map, errors) = Keymap::new(&c);
    assert_eq!(errors.len(), 2);
    assert_eq!(press(&map, Context::Editor, KeyCode::F(10), M::NONE), Some(Action::Save));
}

#[test]
fn prompt_bindings_take_precedence_in_a_prompt() {
    let map = Keymap::new(&Config::default()).0;
    let in_prompt = |c, m| press(&map, Context::Prompt, c, m);
    assert_eq!(in_prompt(KeyCode::Enter, M::NONE), Some(Action::Confirm));
    assert_eq!(editor(KeyCode::Enter, M::NONE), Some(Action::Newline));
    assert_eq!(in_prompt(KeyCode::Char('a'), M::CONTROL), Some(Action::ReplaceAll));
    assert_eq!(in_prompt(KeyCode::Backspace, M::NONE), Some(Action::Backspace));
}

#[test]
fn explorer_keys_fall_back_to_the_editor_ones() {
    let map = Keymap::new(&Config::default()).0;
    let in_tree = |c, m| press(&map, Context::Explorer, c, m);
    assert_eq!(in_tree(KeyCode::Char('a'), M::NONE), Some(Action::NewFile));
    assert_eq!(in_tree(KeyCode::Delete, M::NONE), Some(Action::DeleteEntry));
    assert_eq!(in_tree(KeyCode::Char('q'), M::CONTROL), Some(Action::Quit));
    assert_eq!(editor(KeyCode::Char('a'), M::NONE), Some(Action::InsertChar('a')));
    assert_eq!(press(&map, Context::List, KeyCode::Enter, M::NONE), Some(Action::Confirm));
}

#[test]
fn shortcuts_are_described_for_the_palette() {
    let c = Config::parse("[keys]\n\"ctrl+s\" = \"none\"\n\"alt+enter\" = \"save\"").unwrap();
    let map = Keymap::new(&c).0;
    assert_eq!(map.shortcut(&Action::Save).as_deref(), Some("Alt+Enter"));
    assert_eq!(map.shortcut(&Action::Redo).as_deref(), Some("Ctrl+Y"));
    assert_eq!(map.shortcut(&Action::NewFile).as_deref(), Some("A"));
    assert_eq!(map.shortcut(&Action::ReplaceAll), None, "prompt only");
}

#[test]
fn explorer_and_icon_settings() {
    let c = Config::parse("[ui]\nicons = false\n[explorer]\nwidth = 40").unwrap();
    assert!(!c.ui.icons && c.explorer.show_hidden);
    assert_eq!(c.explorer.width, 40);
    assert!(Config::parse("[explorer]\nwidth = 2").is_err());
}

#[test]
fn the_terminal_only_keeps_a_few_keys_for_the_editor() {
    let map = Keymap::new(&Config::default()).0;
    let in_term = |c, m| press(&map, Context::Terminal, c, m);
    assert_eq!(in_term(KeyCode::Char('j'), M::CONTROL), Some(Action::ToggleTerminal));
    for (code, mods) in [(KeyCode::Char('c'), M::CONTROL), (KeyCode::Enter, M::NONE)] {
        let key = KeyEvent::new(code, mods);
        assert_eq!(map.resolve(Context::Terminal, key), Some(Action::TerminalKey(key)));
    }
    let c = Config::parse("[terminal_keys]\n\"f4\" = \"none\"\n[terminal]\nheight = 20").unwrap();
    let key = KeyEvent::new(KeyCode::F(4), M::NONE);
    assert_eq!(Keymap::new(&c).0.resolve(Context::Terminal, key), Some(Action::TerminalKey(key)));
    assert_eq!(c.terminal.height, 20);
    assert!(Config::parse("[terminal]\nheight = 1").is_err());
}

#[test]
fn command_does_what_control_does() {
    use KeyCode::Char;
    assert_eq!(editor(Char('s'), M::SUPER), Some(Action::Save));
    assert_eq!(editor(Char('z'), M::SUPER), Some(Action::Undo));
    assert_eq!(editor(Char('Z'), M::SUPER | M::SHIFT), Some(Action::Redo));
    assert_eq!(editor(Char('f'), M::SUPER), Some(Action::Find));
    let map = Keymap::new(&Config::default()).0;
    let in_prompt = press(&map, Context::Prompt, Char('a'), M::SUPER);
    assert_eq!(in_prompt, Some(Action::ReplaceAll));
}

#[test]
fn command_keeps_its_mac_meanings() {
    use KeyCode::*;
    assert_eq!(editor(Char('g'), M::SUPER), Some(Action::FindNext));
    assert_eq!(editor(Left, M::SUPER), Some(Action::Move(Motion::Home)));
    assert_eq!(editor(Right, M::SUPER | M::SHIFT), Some(Action::Select(Motion::End)));
    assert_eq!(editor(Up, M::SUPER), Some(Action::Move(Motion::DocStart)));
    assert_eq!(editor(Down, M::SUPER), Some(Action::Move(Motion::DocEnd)));
}

#[test]
fn command_never_quits_nor_types() {
    use KeyCode::*;
    for code in [Char('q'), Char('l'), Char(' '), Char('4'), Backspace] {
        assert_eq!(editor(code, M::SUPER), None, "{code:?}");
    }
}

#[test]
fn command_keys_can_be_bound_and_unbound() {
    let text = "[keys]\n\"cmd+s\" = \"none\"\n\"ctrl+l\" = \"quit\"\n\"super+i\" = \"new\"";
    let (map, errors) = Keymap::new(&Config::parse(text).unwrap());
    assert!(errors.is_empty());
    let with = |c, m| press(&map, Context::Editor, KeyCode::Char(c), m);
    assert_eq!(with('s', M::SUPER), None);
    assert_eq!(with('s', M::CONTROL), Some(Action::Save));
    // A binding of the user's on Ctrl follows on Command.
    assert_eq!(with('l', M::SUPER), Some(Action::Quit));
    assert_eq!(with('i', M::SUPER), Some(Action::New));
    let pressed = KeyEvent::new(KeyCode::Char('i'), M::SUPER);
    assert_eq!(rcode::keymap::config_name(pressed).as_deref(), Some("cmd+i"));
}

#[test]
fn command_in_the_terminal_never_reaches_the_program() {
    let map = Keymap::new(&Config::default()).0;
    let in_term = |c| press(&map, Context::Terminal, KeyCode::Char(c), M::SUPER);
    assert_eq!(in_term('c'), Some(Action::Copy));
    assert_eq!(in_term('j'), Some(Action::ToggleTerminal));
    // Neither an interrupt, nor the letter.
    assert_eq!(in_term('s'), None);
    assert_eq!(in_term('d'), None);
}

#[test]
fn command_is_not_a_vim_command() {
    let map = Keymap::new(&Config::default()).0;
    let normal = |c| press(&map, Context::VimNormal, KeyCode::Char(c), M::SUPER);
    assert_eq!(normal('s'), Some(Action::Save));
    assert_eq!(normal('o'), Some(Action::Open));
    assert_eq!(normal('l'), None);
}

#[test]
fn command_is_shown_only_when_it_can_be_pressed() {
    let mut map = Keymap::new(&Config::default()).0;
    assert_eq!(map.shortcut(&Action::Save).as_deref(), Some("Ctrl+S"));
    map.show_command(true);
    assert_eq!(map.shortcut(&Action::Save).as_deref(), Some("Cmd+S"));
    // Terminals keep Cmd+F and Cmd+Q for themselves.
    assert_eq!(map.shortcut(&Action::Find).as_deref(), Some("Ctrl+F"));
    assert_eq!(map.shortcut(&Action::Quit).as_deref(), Some("Ctrl+Q"));
}

#[test]
fn the_window_has_its_font_and_animations() {
    let config =
        Config::parse("[gui]\nfont = \"Menlo\"\nfont_size = 16\nanimations = false").unwrap();
    assert_eq!((config.gui.font.as_str(), config.gui.font_size), ("Menlo", 16));
    assert!(!config.gui.animations);
    assert_eq!(Config::default().gui.font_size, 12);
    assert!(Config::parse("[gui]\nfont_size = 3").is_err(), "unreadable");
}
