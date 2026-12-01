//! Turning the editor's events back into the bytes a terminal would send.
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use vt100::{MouseProtocolEncoding, MouseProtocolMode};

/// The byte of Ctrl + `c`.
fn control(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as u8 - b'a' + 1,
        ' ' | '@' | '2' => 0,
        '[' | '3' => 27,
        '\\' | '4' => 28,
        ']' | '5' => 29,
        '^' | '6' => 30,
        '_' | '/' | '7' => 31,
        '?' | '8' => 127,
        _ => return None,
    })
}

/// `app_cursor`: the program asked for the other form of the cursor keys.
pub fn encode_key(key: KeyEvent, app_cursor: bool) -> Vec<u8> {
    let has = |m| key.modifiers.contains(m);
    let (shift, ctrl, alt) =
        (has(KeyModifiers::SHIFT), has(KeyModifiers::CONTROL), has(KeyModifiers::ALT));
    // xterm's modifier parameter.
    let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let escaped = |bytes: &[u8]| {
        let prefix: &[u8] = if alt { b"\x1b" } else { b"" };
        [prefix, bytes].concat()
    };
    // Keys ending in a letter, such as the arrows and F1-F4.
    let lettered = |letter: char, application: bool| match (modifier, application) {
        (1, true) => format!("\x1bO{letter}").into_bytes(),
        (1, false) => format!("\x1b[{letter}").into_bytes(),
        _ => format!("\x1b[1;{modifier}{letter}").into_bytes(),
    };
    let numbered = |number: u8| match modifier {
        1 => format!("\x1b[{number}~").into_bytes(),
        _ => format!("\x1b[{number};{modifier}~").into_bytes(),
    };
    match key.code {
        KeyCode::Char(c) => {
            let mut buffer = [0; 4];
            let text = c.encode_utf8(&mut buffer).as_bytes();
            // Windows reports AltGr as Ctrl+Alt: the symbol itself is meant.
            if ctrl && alt && !c.is_ascii_alphabetic() {
                return text.to_vec();
            }
            match control(c).filter(|_| ctrl) {
                Some(byte) => escaped(&[byte]),
                None => escaped(text),
            }
        }
        KeyCode::Enter => escaped(b"\r"),
        KeyCode::Backspace => escaped(if ctrl { b"\x08" } else { b"\x7f" }),
        KeyCode::Tab if shift => b"\x1b[Z".to_vec(),
        KeyCode::Tab => escaped(b"\t"),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Esc => escaped(b"\x1b"),
        KeyCode::Up => lettered('A', app_cursor),
        KeyCode::Down => lettered('B', app_cursor),
        KeyCode::Right => lettered('C', app_cursor),
        KeyCode::Left => lettered('D', app_cursor),
        KeyCode::Home => lettered('H', app_cursor),
        KeyCode::End => lettered('F', app_cursor),
        KeyCode::Insert => numbered(2),
        KeyCode::Delete => numbered(3),
        KeyCode::PageUp => numbered(5),
        KeyCode::PageDown => numbered(6),
        KeyCode::F(n @ 1..=4) => lettered(char::from(b'P' + n - 1), true),
        KeyCode::F(n @ 5..=12) => numbered([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)]),
        _ => Vec::new(),
    }
}

/// Pasted text, marked as such when the program understands it.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return text.into_bytes();
    }
    // Without escape characters, nothing inside can end the paste early.
    format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
}

/// A report for a program following the mouse; positions are relative to its screen.
pub fn encode_mouse(
    event: MouseEvent,
    mode: MouseProtocolMode,
    encoding: MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    use MouseEventKind as K;
    use MouseProtocolMode as Mode;
    let button = |b| match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    let motion = matches!(mode, Mode::ButtonMotion | Mode::AnyMotion);
    let (mut code, release) = match event.kind {
        _ if mode == Mode::None => return None,
        K::Down(b) => (button(b), false),
        K::Up(b) if mode != Mode::Press => (button(b), true),
        K::Drag(b) if motion => (button(b) + 32, false),
        K::Moved if mode == Mode::AnyMotion => (35, false),
        K::ScrollUp => (64, false),
        K::ScrollDown => (65, false),
        K::ScrollLeft => (66, false),
        K::ScrollRight => (67, false),
        _ => return None,
    };
    for (modifier, bit) in
        [(KeyModifiers::SHIFT, 4), (KeyModifiers::ALT, 8), (KeyModifiers::CONTROL, 16)]
    {
        if event.modifiers.contains(modifier) {
            code += bit;
        }
    }
    let (x, y) = (u32::from(event.column) + 1, u32::from(event.row) + 1);
    if encoding == MouseProtocolEncoding::Sgr {
        let end = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes());
    }
    // The older forms offset every number by 32 and do not say which button rose.
    let code = if release { 3 } else { code };
    let limit = if encoding == MouseProtocolEncoding::Utf8 { 2015 } else { 223 };
    if x > limit || y > limit {
        return None;
    }
    let mut report = b"\x1b[M".to_vec();
    for value in [code, x, y] {
        let value = value + 32;
        match encoding {
            MouseProtocolEncoding::Utf8 => {
                let c = char::from_u32(value)?;
                report.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
            _ => report.push(u8::try_from(value).ok()?),
        }
    }
    Some(report)
}
