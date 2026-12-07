//! Keys and wheel of the window, as the events the editor understands.
use gpui::Modifiers;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What to do with a key press.
#[derive(Debug, PartialEq)]
pub enum Press {
    /// Give it to the editor.
    Key(KeyEvent),
    /// Give it to the editor if it is a shortcut; otherwise the keyboard is
    /// writing a character with it.
    IfBound(KeyEvent),
    /// Command+Q closes a program, whatever has the focus.
    Quit,
    /// Typing: the input method gives the text, dead keys included.
    Text,
}

pub fn modifiers(held: Modifiers) -> KeyModifiers {
    let mut mods = KeyModifiers::NONE;
    mods.set(KeyModifiers::CONTROL, held.control);
    mods.set(KeyModifiers::ALT, held.alt);
    mods.set(KeyModifiers::SHIFT, held.shift);
    mods.set(KeyModifiers::SUPER, held.platform);
    mods
}

fn named(key: &str, shift: bool) -> Option<KeyCode> {
    use KeyCode as K;
    Some(match key {
        "enter" => K::Enter,
        "escape" => K::Esc,
        "backspace" => K::Backspace,
        "delete" => K::Delete,
        "tab" if shift => K::BackTab,
        "tab" => K::Tab,
        "up" => K::Up,
        "down" => K::Down,
        "left" => K::Left,
        "right" => K::Right,
        "home" => K::Home,
        "end" => K::End,
        "pageup" => K::PageUp,
        "pagedown" => K::PageDown,
        "insert" => K::Insert,
        _ => K::F(key.strip_prefix('f')?.parse().ok()?),
    })
}

/// `key` is the name GPUI gives to the key.
pub fn press(key: &str, held: Modifiers) -> Press {
    let mods = modifiers(held);
    if let Some(code) = named(key, held.shift) {
        return Press::Key(KeyEvent::new(code, mods));
    }
    let character = match key {
        "space" => ' ',
        _ => match (key.chars().next(), key.chars().nth(1)) {
            (Some(c), None) => c,
            // Keys without a use here: volume, brightness...
            _ => return Press::Text,
        },
    };
    let event = KeyEvent::new(KeyCode::Char(character), mods);
    if held.platform && character == 'q' && !held.control && !held.alt {
        return Press::Quit;
    }
    match (held.platform, held.control, held.alt) {
        (true, ..) | (false, true, false) => Press::Key(event),
        // Option on macOS and AltGr elsewhere write characters.
        (false, _, true) => Press::IfBound(event),
        (false, false, false) => Press::Text,
    }
}

/// Collects scrolled pixels until they make a line or a column.
#[derive(Default)]
pub struct Wheel {
    x: f32,
    y: f32,
}

impl Wheel {
    /// Whole lines and columns to scroll: positive towards the end of the text.
    /// `x` and `y` are how far the content is pushed, in cells.
    pub fn add(&mut self, x: f32, y: f32) -> (i32, i32) {
        self.x -= x;
        self.y -= y;
        let (lines, cols) = (self.y.trunc(), self.x.trunc());
        self.y -= lines;
        self.x -= cols;
        // A far jump of the pointer is not worth thousands of events.
        (lines.clamp(-60.0, 60.0) as i32, cols.clamp(-60.0, 60.0) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcode::action::Action;
    use rcode::config::Config;
    use rcode::keymap::{Context, Keymap};

    fn held(control: bool, alt: bool, shift: bool, platform: bool) -> Modifiers {
        Modifiers { control, alt, shift, platform, ..Default::default() }
    }

    fn action(key: &str, mods: Modifiers) -> Option<Action> {
        match press(key, mods) {
            Press::Key(event) | Press::IfBound(event) => {
                Keymap::new(&Config::default()).0.resolve(Context::Editor, event)
            }
            Press::Quit => Some(Action::Quit),
            Press::Text => None,
        }
    }

    #[test]
    fn shortcuts_reach_the_editor_actions() {
        let none = held(false, false, false, false);
        let command = held(false, false, false, true);
        assert_eq!(action("s", command), Some(Action::Save));
        assert_eq!(action("q", command), Some(Action::Quit));
        assert_eq!(action("p", held(false, false, true, true)), Some(Action::Palette));
        assert_eq!(action("s", held(true, false, false, false)), Some(Action::Save));
        assert_eq!(action("f1", none), Some(Action::Palette));
        assert!(action("tab", held(false, false, true, false)).is_some());
    }

    #[test]
    fn command_q_quits_even_from_the_terminal() {
        // Given as a key, the shell would receive it.
        assert_eq!(press("q", held(false, false, false, true)), Press::Quit);
    }

    #[test]
    fn typing_is_left_to_the_input_method() {
        let none = held(false, false, false, false);
        assert_eq!(press("a", none), Press::Text);
        assert_eq!(press("é", held(false, false, true, false)), Press::Text);
        assert_eq!(press("space", none), Press::Text);
        // A French keyboard writes `{` with Option: only bound keys are taken.
        assert!(matches!(press("(", held(false, true, false, false)), Press::IfBound(_)));
    }

    #[test]
    fn the_wheel_gives_whole_lines() {
        let mut wheel = Wheel::default();
        // Pushing the content up shows what follows.
        assert_eq!(wheel.add(0.0, -0.4), (0, 0));
        assert_eq!(wheel.add(0.0, -0.7), (1, 0));
        assert_eq!(wheel.add(0.0, 3.2), (-3, 0));
        assert_eq!(wheel.add(-2.0, 0.0), (0, 2));
    }
}
