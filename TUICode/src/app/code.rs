//! Language server features: requests, answers, diagnostics, jumps and renaming.
use super::App;
use super::Focus;
use crate::action::Action;
use crate::lsp::position::{Encoding, from_position};
use crate::lsp::{Ask, Event, Manager, TextChange};
use crate::workspace::DocId;
use ropey::Rope;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

/// A diagnostic or syntax error, located in the current text.
pub struct Problem {
    /// Chars.
    pub range: Range<usize>,
    pub line: usize,
    /// 1 error, 2 warning, 3 information, 4 hint.
    pub severity: u8,
    pub message: String,
}

/// What an answer is expected for.
pub(super) enum Request {
    Completion {
        doc: DocId,
        start: usize,
    },
    /// Edits elsewhere are valid while the text before `from` is unchanged.
    Resolve {
        doc: DocId,
        from: usize,
        text: Rope,
    },
    Definition {
        doc: DocId,
    },
    References {
        doc: DocId,
    },
    /// Whether the name under the pointer has a definition.
    Hover,
    /// What is said about a name.
    Info,
    Format {
        doc: DocId,
        revision: u64,
        save: bool,
    },
    Actions {
        doc: DocId,
        revisions: Vec<(DocId, u64)>,
    },
    /// A command of a chosen fix.
    Command,
    /// The revision of every document when renaming was asked.
    Rename {
        revisions: Vec<(DocId, u64)>,
    },
}

#[derive(Default)]
pub(super) struct Code {
    pub manager: Manager,
    pub requests: HashMap<u64, Request>,
    /// Positions to come back to.
    pub jumps: Vec<(PathBuf, usize)>,
}

/// Converts the changes of one file to char ranges; `None` if they overlap.
pub(super) fn ranges(
    rope: &Rope,
    changes: &[TextChange],
    encoding: Encoding,
) -> Option<Vec<(Range<usize>, String)>> {
    let at = |p| from_position(rope, p, encoding);
    let list: Vec<_> = changes.iter().map(|c| (at(c.start)..at(c.end), c.text.clone())).collect();
    let mut sorted: Vec<&Range<usize>> = list.iter().map(|e| &e.0).collect();
    sorted.sort_by_key(|r| (r.start, r.end));
    let valid = sorted.iter().all(|r| r.start <= r.end)
        && sorted.windows(2).all(|w| w[0].end <= w[1].start);
    valid.then_some(list)
}

impl App {
    /// The problems of a document: the server's diagnostics once it has sent
    /// some, else the syntax errors.
    pub fn problems(&self, id: DocId) -> Vec<Problem> {
        let rope = self.workspace.document(id).rope();
        let mut list: Vec<Problem> = match self.code.manager.diagnostics(id) {
            Some((diagnostics, encoding)) => diagnostics
                .iter()
                .map(|d| {
                    let start = from_position(rope, d.start, encoding);
                    let end = from_position(rope, d.end, encoding).max(start);
                    let line = rope.char_to_line(start);
                    let message = d.message.clone();
                    Problem { range: start..end, line, severity: d.severity, message }
                })
                .collect(),
            None => self
                .highlighter
                .errors(id)
                .iter()
                .map(|e| {
                    // An unreadable region may be huge: mark its first line only.
                    let char_of = |byte: usize| rope.byte_to_char(byte.min(rope.len_bytes()));
                    let start = char_of(e.start);
                    let line = rope.char_to_line(start);
                    let end =
                        char_of(e.end).min(rope.line_to_char(line) + rope.line(line).len_chars());
                    let message = e.message.clone();
                    Problem { range: start..end.max(start), line, severity: 1, message }
                })
                .collect(),
        };
        list.sort_by_key(|p| (p.range.start, p.severity));
        list
    }

    /// Problems of the focused document.
    pub fn diagnostics(&self) -> Vec<Problem> {
        self.problems(self.view().doc)
    }

    /// The long task a server is busy with.
    pub fn server_progress(&self) -> Option<&str> {
        self.code.manager.progress()
    }

    pub(super) fn code_action(&mut self, action: Action) {
        use Action::*;
        self.focus = Focus::Editor;
        match action {
            Complete => self.want_completion(None, true),
            GotoDefinition => self.ask_server(Ask::Definition),
            FindReferences => self.ask_server(Ask::References),
            RenameSymbol => self.ask_symbol_name(),
            GoBack => self.go_back(),
            NextDiagnostic | PrevDiagnostic => self.jump_problem(action == NextDiagnostic),
            Diagnostics => self.list_diagnostics(),
            RestartServers => {
                self.code.manager.restart();
                self.code.requests.clear();
                self.notify("Serveurs de langage redémarrés");
            }
            _ => {}
        }
    }

    /// Sends a request about the cursor.
    pub(super) fn ask_server(&mut self, ask: Ask) {
        self.sync_documents();
        let doc = self.view().doc;
        let kind = match ask {
            Ask::References => Request::References { doc },
            _ => Request::Definition { doc },
        };
        let definition = matches!(ask, Ask::Definition);
        let target = self.workspace.document(doc);
        match self.code.manager.request(doc, ask, target.rope(), target.cursor()) {
            Ok(ticket) => {
                self.code.requests.insert(ticket, kind);
            }
            Err(e) if definition => self.find_elsewhere(e),
            Err(e) => self.notify(e),
        }
    }

    pub(super) fn server_event(&mut self, event: Event) {
        match event {
            Event::Ready => {}
            Event::Notice(message) => self.notify(&message),
            Event::Completion { ticket, items, incomplete, encoding } => {
                self.show_completion(ticket, items, incomplete, encoding);
            }
            Event::Resolved { ticket, changes, encoding } => {
                let Some(Request::Resolve { doc, from, text }) = self.code.requests.remove(&ticket)
                else {
                    return;
                };
                if !self.workspace.is_open(doc) {
                    return;
                }
                let target = self.workspace.document_mut(doc);
                let rope = target.rope();
                let unchanged =
                    from <= rope.len_chars() && rope.slice(..from) == text.slice(..from);
                if let Some(edits) = ranges(rope, &changes, encoding)
                    && unchanged
                    && edits.iter().all(|e| e.0.end <= from)
                {
                    target.apply_edits(edits, None);
                    self.view.follow = true;
                }
            }
            Event::Locations { ticket, locations, encoding } => {
                match self.code.requests.remove(&ticket) {
                    // The user has moved on to another file: do not pull them away.
                    Some(Request::Definition { doc }) if doc == self.view().doc => {
                        match &locations[..] {
                            [] => self.find_elsewhere("Aucune définition trouvée"),
                            [one] => self.follow(one.clone(), encoding),
                            _ => self.list_places(locations, encoding),
                        }
                    }
                    Some(Request::References { doc }) if doc == self.view().doc => {
                        match locations.is_empty() {
                            true => self.notify("Aucune référence trouvée"),
                            false => self.list_places(locations, encoding),
                        }
                    }
                    Some(Request::Hover) => self.link_answer(ticket, !locations.is_empty()),
                    _ => {}
                }
            }
            Event::Info { ticket, lines } => {
                if matches!(self.code.requests.remove(&ticket), Some(Request::Info)) {
                    self.information(lines, None);
                }
            }
            Event::Formatted { ticket, changes, encoding, failed } => {
                self.formatted(ticket, changes, encoding, failed);
            }
            Event::Actions { ticket, actions, encoding } => {
                self.fixes_arrived(ticket, actions, encoding);
            }
            Event::Apply { edit, encoding } => {
                let revisions = self.revisions();
                self.apply_changes(edit, encoding, &revisions, ("Correction", "Corrigé"));
            }
            Event::Rename { ticket, edit, encoding } => {
                if let Some(Request::Rename { revisions }) = self.code.requests.remove(&ticket) {
                    self.apply_changes(edit, encoding, &revisions, ("Renommage", "Renommé"));
                }
            }
        }
    }
}
