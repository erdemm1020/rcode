//! Reading and writing key names.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(super) type Key = (KeyCode, KeyModifiers);

/// The modifiers making a key a command rather than text. `SUPER` is Command on
/// macOS, reported by the terminals speaking the Kitty keyboard protocol.
const CHORD: KeyModifiers =
    KeyModifiers::CONTROL.union(KeyModifiers::ALT).union(KeyModifiers::SUPER);

pub(super) fn normalize(code: KeyCode, mods: KeyModifiers) -> Key {
    let mut mods = mods & (CHORD | KeyModifiers::SHIFT);
    let chord = mods.intersects(CHORD);
    match code {
        KeyCode::BackTab => (KeyCode::Tab, mods | KeyModifiers::SHIFT),
        KeyCode::Char(c) if chord && c.is_uppercase() => {
            let lower = c.to_lowercase().next().unwrap_or(c);
            (KeyCode::Char(lower), mods | KeyModifiers::SHIFT)
        }
        KeyCode::Char(_) if !chord => {
            mods.remove(KeyModifiers::SHIFT);
            (code, mods)
        }
        _ => (code, mods),
    }
}

/// Parses `"ctrl+shift+z"`, `"f3"`, `"alt+enter"`...
pub(super) fn parse_key(text: &str) -> Option<Key> {
    let text = text.to_lowercase();
    let mut parts: Vec<&str> = text.split('+').collect();
    let name = parts.pop()?;
    let mut mods = KeyModifiers::NONE;
    for part in parts {
        mods |= match part {
            "ctrl" => KeyModifiers::CONTROL,
            "alt" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            "cmd" | "super" => KeyModifiers::SUPER,
            _ => return None,
        };
    }
    let code = match name {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "insert" => KeyCode::Insert,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "space" => KeyCode::Char(' '),
        "plus" => KeyCode::Char('+'),
        _ => {
            let mut chars = name.chars();
            let first = chars.next()?;
            match chars.as_str() {
                "" => KeyCode::Char(first),
                n if first == 'f' => KeyCode::F(n.parse().ok().filter(|n| (1..=12).contains(n))?),
                _ => return None,
            }
        }
    };
    Some(normalize(code, mods))
}

/// How a key pressed would be written in the configuration. `None` for the keys
/// needed to type and move.
pub fn config_name(event: KeyEvent) -> Option<String> {
    let (code, mods) = normalize(event.code, event.modifiers);
    let chord = mods.intersects(CHORD);
    let name = match code {
        KeyCode::Char(' ') if chord => "space".into(),
        KeyCode::Char('+') if chord => "plus".into(),
        KeyCode::Char(c) if chord => c.to_string(),
        KeyCode::F(n @ 1..=12) => format!("f{n}"),
        KeyCode::Enter if chord => "enter".into(),
        KeyCode::Tab if chord => "tab".into(),
        KeyCode::Backspace if chord => "backspace".into(),
        KeyCode::Left if chord => "left".into(),
        KeyCode::Right if chord => "right".into(),
        KeyCode::Up if chord => "up".into(),
        KeyCode::Down if chord => "down".into(),
        KeyCode::Home if chord => "home".into(),
        KeyCode::End if chord => "end".into(),
        KeyCode::PageUp if chord => "pageup".into(),
        KeyCode::PageDown if chord => "pagedown".into(),
        KeyCode::Delete if chord => "delete".into(),
        KeyCode::Insert => "insert".into(),
        _ => return None,
    };
    let prefixes = [
        (KeyModifiers::CONTROL, "ctrl+"),
        (KeyModifiers::ALT, "alt+"),
        (KeyModifiers::SUPER, "cmd+"),
        (KeyModifiers::SHIFT, "shift+"),
    ];
    let prefix: String = prefixes.iter().filter(|p| mods.contains(p.0)).map(|p| p.1).collect();
    Some(prefix + &name)
}

pub(super) fn describe((code, mods): Key) -> String {
    let mut text = String::new();
    for (flag, name) in [
        (KeyModifiers::CONTROL, "Ctrl+"),
        (KeyModifiers::ALT, "Alt+"),
        (KeyModifiers::SUPER, "Cmd+"),
        (KeyModifiers::SHIFT, "Shift+"),
    ] {
        if mods.contains(flag) {
            text.push_str(name);
        }
    }
    text + &match code {
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Char(c) => c.to_uppercase().to_string(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        other => format!("{other:?}"),
    }
}

/// Command keys that macOS or the terminal usually keep: another binding of the
/// same command is better shown.
pub(super) fn kept_by_terminal((code, mods): Key) -> bool {
    match code {
        KeyCode::Char(c) if mods.contains(KeyModifiers::SHIFT) => "dptw[]".contains(c),
        KeyCode::Char(c) => "qwntadfhm,[]-=".contains(c) || c.is_ascii_digit(),
        _ => true,
    }
}
