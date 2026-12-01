//! System clipboard, with OSC 52 for remote sessions.
use std::io::Write;

pub struct Clipboard {
    /// Last copied text, used when no system clipboard is reachable.
    memory: String,
    use_system: bool,
    /// Opened on first use to keep startup fast. Must stay alive on Linux.
    system: Option<arboard::Clipboard>,
}

impl Clipboard {
    pub fn system() -> Self {
        Self { memory: String::new(), use_system: true, system: None }
    }

    /// Private to the editor.
    pub fn internal() -> Self {
        Self { use_system: false, ..Self::system() }
    }

    /// The local clipboard, unless it belongs to the remote end of an SSH session.
    fn handle(&mut self) -> Option<&mut arboard::Clipboard> {
        if !self.use_system || std::env::var_os("SSH_CONNECTION").is_some() {
            return None;
        }
        if self.system.is_none() {
            self.system = arboard::Clipboard::new().ok();
        }
        self.system.as_mut()
    }

    pub fn set(&mut self, text: &str) {
        self.memory = text.to_string();
        let stored = self.handle().is_some_and(|c| c.set_text(text).is_ok());
        if !stored && self.use_system {
            // Ask the terminal to do it.
            let mut out = std::io::stdout();
            let _ = out.write_all(osc52(text).as_bytes()).and_then(|()| out.flush());
        }
    }

    pub fn get(&mut self) -> String {
        match self.handle().map(|c| c.get_text()) {
            Some(Ok(text)) => text,
            Some(Err(arboard::Error::ContentNotAvailable)) => String::new(),
            _ => self.memory.clone(),
        }
    }
}

/// The escape sequence that sets the terminal's clipboard.
pub fn osc52(text: &str) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("\x1b]52;c;");
    for chunk in text.as_bytes().chunks(3) {
        let mut b = [0; 4];
        b[1..=chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes(b);
        for i in 0..4 {
            match i <= chunk.len() {
                true => out.push(char::from(DIGITS[(n >> (18 - 6 * i)) as usize & 63])),
                false => out.push('='),
            }
        }
    }
    out.push('\x07');
    out
}
