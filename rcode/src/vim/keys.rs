//! What each key does in normal and visual modes.
use super::motion::motion;
use super::object::object;
use super::{Effect, Mode, Operator, Pending, Vim, Wait, clamp};
use crate::action::Action;
use crate::clipboard::Clipboard;
use crate::text::Document;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A key as the engine reads it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Key {
    Char(char),
    Ctrl(char),
    Escape,
    Other,
}

fn read(event: KeyEvent) -> Key {
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
    let altgr = ctrl && event.modifiers.contains(KeyModifiers::ALT);
    match event.code {
        KeyCode::Char('c' | '[') if ctrl && !altgr => Key::Escape,
        KeyCode::Char(c) if ctrl && !altgr => Key::Ctrl(c.to_ascii_lowercase()),
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Esc => Key::Escape,
        KeyCode::Left | KeyCode::Backspace => Key::Char('h'),
        KeyCode::Right => Key::Char('l'),
        KeyCode::Up => Key::Char('k'),
        KeyCode::Down | KeyCode::Enter => Key::Char('j'),
        KeyCode::Home => Key::Char('0'),
        KeyCode::End => Key::Char('$'),
        KeyCode::PageUp => Key::Ctrl('b'),
        KeyCode::PageDown => Key::Ctrl('f'),
        KeyCode::Delete => Key::Char('x'),
        _ => Key::Other,
    }
}

pub(super) fn operator(c: char) -> Option<Operator> {
    Some(match c {
        'd' => Operator::Delete,
        'c' => Operator::Change,
        'y' => Operator::Yank,
        '>' => Operator::Indent,
        '<' => Operator::Outdent,
        _ => return None,
    })
}

impl Vim {
    /// A key typed in normal or visual mode; in insert mode, only Escape comes.
    pub fn key(
        &mut self,
        event: KeyEvent,
        doc: &mut Document,
        clipboard: &mut Clipboard,
    ) -> Vec<Effect> {
        if self.mode == Mode::Insert {
            self.escape(doc);
            return Vec::new();
        }
        let key = read(event);
        self.keys.push(event);
        // Neither undoing nor repeating is a change to repeat.
        let repeats = !matches!(
            self.keys.first().map(|&k| read(k)),
            Some(Key::Char('u' | '.') | Key::Ctrl('r'))
        );
        if let Key::Char(c) = key {
            self.pending.shown.push(c);
        }
        let revision = doc.revision();
        let effects = self.normal(key, doc, clipboard);
        match self.mode {
            Mode::Insert => {
                let keys = std::mem::take(&mut self.keys);
                if !self.replaying {
                    self.change = super::Change { keys, typed: Vec::new() };
                }
                self.pending = Pending::default();
            }
            Mode::Normal => {
                let waiting = self.pending.count.is_some()
                    || self.pending.operator.is_some()
                    || self.pending.wait != Wait::Nothing
                    || self.pending.clipboard;
                if !waiting {
                    if doc.revision() != revision && repeats && !self.replaying {
                        let keys = std::mem::take(&mut self.keys);
                        self.last = Some(super::Change { keys, typed: Vec::new() });
                    }
                    self.keys.clear();
                    self.pending.shown.clear();
                }
                clamp(doc);
            }
            Mode::Visual | Mode::VisualLine => {}
        }
        effects
    }

    pub(super) fn cancel(&mut self) {
        self.pending = Pending::default();
        if self.is_visual() {
            self.mode = Mode::Normal;
        }
    }

    fn normal(&mut self, key: Key, doc: &mut Document, clipboard: &mut Clipboard) -> Vec<Effect> {
        let wait = std::mem::take(&mut self.pending.wait);
        if key == Key::Escape {
            self.cancel();
            return Vec::new();
        }
        if wait != Wait::Nothing {
            return self.complete(wait, key, doc, clipboard);
        }
        if let Key::Char(c @ '0'..='9') = key
            && (c != '0' || self.pending.count.is_some())
        {
            let digit = c as usize - '0' as usize;
            let count = self.pending.count.unwrap_or(0);
            self.pending.count = Some((count * 10 + digit).min(100_000));
            return Vec::new();
        }
        if self.is_visual() && self.visual(key, doc, clipboard) {
            return Vec::new();
        }
        if let Key::Char(c) = key {
            if let Some((pending, _)) = self.pending.operator {
                match operator(c) {
                    // `dd`, `yy`...: whole lines.
                    Some(same) if same == pending => {
                        self.lines(doc, clipboard);
                        return Vec::new();
                    }
                    Some(_) => {
                        self.cancel();
                        return Vec::new();
                    }
                    None if c == 'i' || c == 'a' => {
                        self.pending.wait = Wait::Object { around: c == 'a' };
                        return Vec::new();
                    }
                    None => {}
                }
            } else if !self.is_visual()
                && let Some(new) = operator(c)
            {
                let count = self.pending.count.take().unwrap_or(1);
                self.pending.operator = Some((new, count));
                return Vec::new();
            }
        }
        let waits = match key {
            Key::Char('g') => Some(Wait::G),
            Key::Char(c @ ('f' | 'F' | 't' | 'T')) => Some(Wait::Find(c)),
            _ => None,
        };
        if let Some(wait) = waits {
            self.pending.wait = wait;
            return Vec::new();
        }
        if self.travel(key, doc, clipboard) {
            return Vec::new();
        }
        // The remaining commands do not follow an operator.
        if self.pending.operator.is_some() || self.is_visual() {
            self.cancel();
            return Vec::new();
        }
        self.command(key, doc, clipboard)
    }

    /// The second key of a two key command.
    fn complete(
        &mut self,
        wait: Wait,
        key: Key,
        doc: &mut Document,
        clipboard: &mut Clipboard,
    ) -> Vec<Effect> {
        let Key::Char(c) = key else {
            self.cancel();
            return Vec::new();
        };
        let run = |action| vec![Effect::Run(action)];
        match wait {
            Wait::G if c == 'g' => {
                let count = self.count();
                let target = motion(doc, 'g', count);
                self.apply_motion(doc, clipboard, target);
            }
            Wait::G if c == 't' || c == 'T' => {
                self.cancel();
                return run(if c == 't' { Action::NextFile } else { Action::PrevFile });
            }
            Wait::G if c == 'd' => {
                self.cancel();
                return run(Action::GotoDefinition);
            }
            Wait::Find(kind) => {
                self.last_find = Some((kind, c));
                let count = self.count();
                match super::motion::find(doc, kind, c, count.unwrap_or(1)) {
                    Some(target) => self.apply_motion(doc, clipboard, Some(target)),
                    None => self.cancel(),
                }
            }
            Wait::Replace => {
                let count = self.count().unwrap_or(1);
                self.replace(doc, c, count);
            }
            Wait::Object { around } => match object(doc, c, around) {
                Some(range) if self.is_visual() && !range.is_empty() => {
                    self.anchor = range.start;
                    doc.set_cursor(range.end - 1, false);
                }
                Some(range) => self.operate(doc, clipboard, range, false),
                None => self.cancel(),
            },
            Wait::Register if c == '+' || c == '*' => self.pending.clipboard = true,
            Wait::Window => {
                self.cancel();
                return match c {
                    'v' => run(Action::SplitRight),
                    's' => run(Action::SplitDown),
                    'w' | 'l' | 'j' => run(Action::NextPane),
                    'h' | 'k' => run(Action::PrevPane),
                    'q' | 'c' => run(Action::ClosePane),
                    _ => Vec::new(),
                };
            }
            _ => self.cancel(),
        }
        Vec::new()
    }

    /// The count typed before the operator and before the motion, multiplied.
    pub(super) fn count(&mut self) -> Option<usize> {
        let typed = self.pending.count.take();
        match self.pending.operator {
            Some((_, before)) if before > 1 || typed.is_some() => {
                Some(before.saturating_mul(typed.unwrap_or(1)))
            }
            _ => typed,
        }
    }
}
