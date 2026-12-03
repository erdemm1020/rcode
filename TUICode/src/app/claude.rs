//! Claude Code, the program itself, in a panel on the right. The editor never
//! handles its credentials: it starts it, and pastes text it can then send.
use super::{App, Focus};
use crate::terminal::{Shell, encode_paste};
use crate::workspace::slashed;
use std::path::Path;

/// Variables that would have it billed per use instead of by the subscription.
const WITHOUT: &[&str] = &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"];

impl App {
    /// Shows and focuses Claude Code, or hides it when it already has the focus.
    pub(super) fn claude_code(&mut self) {
        let shown = self.terminals.current().is_some_and(|s| s.claude);
        if self.focus == Focus::Terminal && shown {
            return self.hide_terminal();
        }
        self.open_claude();
    }

    /// True when Claude Code now has the focus.
    fn open_claude(&mut self) -> bool {
        if let Some(index) = self.terminals.find(true) {
            self.terminals.activate(index);
            self.focus_terminal();
        } else {
            let program = self.config.terminal.claude.clone();
            let shell = Shell { program, args: Vec::new(), without: WITHOUT };
            if let Err(e) = self.start_terminal(shell, "claude".into(), true) {
                let program = &self.config.terminal.claude;
                let why = e.lines().next().unwrap_or("");
                self.notify(&format!("Claude Code introuvable (« {program} ») : {why}"));
                return false;
            }
        }
        self.view.follow = true;
        true
    }

    /// What names the selection, or the whole file, for Claude Code.
    fn for_claude(&self) -> Option<String> {
        let doc = self.doc();
        let named = doc.path().map(|path| {
            let root = self.project_root();
            slashed(path.strip_prefix(&root).unwrap_or(path))
        });
        let Some(selected) = doc.selection() else {
            return named.map(|name| mention(&name));
        };
        let first = doc.line_of(selected.start) + 1;
        let last = doc.line_of(selected.end - 1) + 1;
        let mut text = doc.rope().slice(selected).to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let place = named.map_or_else(String::new, |name| {
            let lines = match first == last {
                true => format!("ligne {first}"),
                false => format!("lignes {first}-{last}"),
            };
            format!("{}({lines}) :\n", mention(&name))
        });
        Some(format!("{place}```\n{text}```\n"))
    }

    pub(super) fn send_to_claude(&mut self) {
        if self.doc().is_image() {
            return self.notify("Rien à envoyer");
        }
        let Some(text) = self.for_claude() else {
            return self.notify("Rien à envoyer : sélectionnez du texte ou ouvrez un fichier");
        };
        let unsaved = self.doc().path().is_some() && self.doc().is_modified();
        if !self.open_claude() {
            return;
        }
        self.for_claude_later = Some(text);
        self.deliver_to_claude();
        if unsaved {
            self.notify("Attention : Claude lit le disque, le fichier n'est pas enregistré");
        }
    }

    /// Pastes what waits, once the program tells it can tell a paste from typing:
    /// before that, every line break would send the message.
    pub(super) fn deliver_to_claude(&mut self) {
        if self.for_claude_later.is_none() {
            return;
        }
        let Some(index) = self.terminals.find(true) else {
            self.for_claude_later = None;
            return;
        };
        let session = &mut self.terminals.sessions[index];
        if !session.screen.vt().bracketed_paste() {
            return;
        }
        if let Some(text) = self.for_claude_later.take() {
            session.screen.scroll_to_bottom();
            session.pty.write(&encode_paste(&text, true));
        }
    }
}

/// `@file `, which Claude Code reads; a name with blanks is only quoted.
fn mention(name: &str) -> String {
    match Path::new(name).to_string_lossy().contains(char::is_whitespace) {
        true => format!("`{name}` "),
        false => format!("@{name} "),
    }
}
