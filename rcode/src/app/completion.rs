//! The completion popup.
use super::App;
use super::Focus;
use super::code::Request;
use crate::action::Action;
use crate::lsp::position::{Encoding, from_position};
use crate::lsp::{Ask, CompletionItem};
use crate::text::{Document, Motion, is_identifier};
use crate::workspace::DocId;

const PAGE: usize = 8;

pub struct Completion {
    doc: DocId,
    /// Start of the word being completed.
    pub start: usize,
    pub items: Vec<CompletionItem>,
    /// Indices of the items matching what was typed, best first.
    pub shown: Vec<usize>,
    pub selected: usize,
    /// First visible row.
    pub top: usize,
    incomplete: bool,
    encoding: Encoding,
}

/// Where the text replaced by `item` starts: at the word, or before if the
/// server says so.
fn item_start(doc: &Document, item: &CompletionItem, word: usize, encoding: Encoding) -> usize {
    let line_start = doc.line_start(doc.line_of(word));
    item.start
        .map(|p| from_position(doc.rope(), p, encoding))
        .filter(|&p| p >= line_start && p <= word)
        .unwrap_or(word)
}

/// 0: same start, 1: same start ignoring case, 2: letters in order.
fn quality(filter: &str, typed: &str) -> Option<u8> {
    if filter.starts_with(typed) {
        return Some(0);
    }
    let (filter, typed) = (filter.to_lowercase(), typed.to_lowercase());
    if filter.starts_with(&typed) {
        return Some(1);
    }
    let mut letters = filter.chars();
    typed.chars().all(|c| letters.any(|l| l == c)).then_some(2)
}

impl Completion {
    pub fn labels(&self) -> Vec<String> {
        self.shown.iter().map(|&i| self.items[i].label.clone()).collect()
    }

    /// Filters by what is typed now. False when the popup has no reason to stay.
    fn refilter(&mut self, doc: &Document) -> bool {
        let cursor = doc.cursor();
        let inside = cursor >= self.start
            && doc.rope().chars_at(self.start).take(cursor - self.start).all(is_identifier);
        if !inside {
            return false;
        }
        let typed = |item| {
            let from = item_start(doc, item, self.start, self.encoding);
            doc.rope().slice(from..cursor).to_string()
        };
        let mut found: Vec<(u8, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| Some((quality(&item.filter, &typed(item))?, i)))
            .collect();
        found.sort_by(|a, b| {
            let key = |f: &(u8, usize)| (f.0, &self.items[f.1].sort, &self.items[f.1].label);
            key(a).cmp(&key(b))
        });
        self.shown = found.into_iter().map(|f| f.1).collect();
        (self.selected, self.top) = (0, 0);
        match self.shown[..] {
            [] => false,
            // Nothing left to add.
            [only] => self.items[only].text != typed(&self.items[only]),
            _ => true,
        }
    }
}

impl App {
    pub fn completion(&self) -> Option<&Completion> {
        self.popup.as_ref()
    }

    pub(super) fn close_completion(&mut self) {
        self.popup = None;
        self.awaited = None;
        self.wanted = None;
    }

    /// Asks for completions once the server has the latest text.
    pub(super) fn want_completion(&mut self, trigger: Option<char>, manual: bool) {
        self.wanted = Some((trigger, manual));
    }

    pub(super) fn send_wanted(&mut self) {
        let Some((trigger, manual)) = self.wanted.take() else { return };
        if self.focus != Focus::Editor || self.prompt.is_some() || self.palette.is_some() {
            return;
        }
        let id = self.view().doc;
        let doc = self.workspace.document(id);
        let (cursor, start) = (doc.cursor(), doc.identifier_start(doc.cursor()));
        let ask = Ask::Completion(trigger);
        match self.code.manager.request(id, ask, doc.rope(), cursor) {
            Ok(ticket) => {
                self.awaited = Some(ticket);
                self.code.requests.insert(ticket, Request::Completion { doc: id, start });
            }
            Err(e) if manual => self.notify(e),
            Err(_) => {}
        }
    }

    /// Called after a character was typed in the editor.
    pub(super) fn typed(&mut self, c: char) {
        let auto = self.config.lsp.auto_complete;
        if is_identifier(c) {
            if self.popup.is_some() {
                let again = self.popup.as_ref().is_some_and(|p| p.incomplete);
                self.update_completion();
                if again {
                    self.want_completion(None, false);
                }
            } else if auto {
                let doc = self.doc();
                let start = doc.identifier_start(doc.cursor());
                // Typing a number is not looking for a name.
                if !doc.rope().char(start).is_numeric() {
                    self.want_completion(None, false);
                }
            }
        } else {
            self.close_completion();
            if auto && self.code.manager.is_trigger(self.view().doc, c) {
                self.want_completion(Some(c), false);
            }
        }
    }

    /// Called after a character was erased.
    pub(super) fn erased(&mut self) {
        let cursor = self.doc().cursor();
        if self.popup.as_ref().is_some_and(|p| cursor <= p.start) {
            self.close_completion();
        } else {
            self.update_completion();
        }
    }

    fn update_completion(&mut self) {
        let Some(popup) = self.popup.as_mut() else { return };
        if !popup.refilter(self.workspace.doc()) {
            self.popup = None;
        }
    }

    pub(super) fn show_completion(
        &mut self,
        ticket: u64,
        items: Vec<CompletionItem>,
        incomplete: bool,
        encoding: Encoding,
    ) {
        if self.awaited != Some(ticket) {
            return;
        }
        self.awaited = None;
        let Some(Request::Completion { doc, start }) = self.code.requests.remove(&ticket) else {
            return;
        };
        let busy = self.focus != Focus::Editor || self.prompt.is_some() || self.palette.is_some();
        if busy || self.view().doc != doc {
            return;
        }
        let (shown, selected, top) = (Vec::new(), 0, 0);
        let mut popup =
            Completion { doc, start, items, shown, selected, top, incomplete, encoding };
        self.popup = popup.refilter(self.doc()).then_some(popup);
    }

    pub(super) fn completion_action(&mut self, action: Action) {
        use Action::*;
        let Some(popup) = self.popup.as_mut() else { return };
        let count = popup.shown.len().max(1);
        match action {
            Move(Motion::Up) => popup.selected = (popup.selected + count - 1) % count,
            Move(Motion::Down) => popup.selected = (popup.selected + 1) % count,
            Move(Motion::PageUp) => popup.selected = popup.selected.saturating_sub(PAGE),
            Move(Motion::PageDown) => popup.selected = (popup.selected + PAGE).min(count - 1),
            Confirm => self.accept_completion(),
            CompletionClick(index) => {
                popup.selected = index.min(count - 1);
                self.accept_completion();
            }
            Cancel => {
                self.close_completion();
                // With Vim, Escape also ends the insertion.
                self.vim_escape();
            }
            other => self.run(other),
        }
    }

    fn accept_completion(&mut self) {
        let Some(popup) = self.popup.take() else { return };
        self.close_completion();
        let Some(item) = popup.shown.get(popup.selected).map(|&i| &popup.items[i]) else { return };
        if self.view().doc != popup.doc {
            return;
        }
        self.view.follow = true;
        let doc = self.workspace.doc_mut();
        let cursor = doc.cursor();
        let from = item_start(doc, item, popup.start, popup.encoding).min(cursor);
        let at = |p| from_position(doc.rope(), p, popup.encoding);
        let main = (from..cursor, item.text.clone());
        let mut edits = vec![main.clone()];
        edits.extend(item.extra.iter().map(|c| (at(c.start)..at(c.end), c.text.clone())));
        if !doc.apply_edits(edits, Some(0)) {
            doc.apply_edits(vec![main], Some(0));
        }
        // Some servers only compute imports for the chosen item.
        if item.extra.is_empty() {
            let text = doc.rope().clone();
            let raw = item.raw.clone();
            self.sync_documents();
            let doc = self.workspace.document(popup.doc);
            let asked = self.code.manager.request(popup.doc, Ask::Resolve(raw), doc.rope(), from);
            if let Ok(ticket) = asked {
                let request = Request::Resolve { doc: popup.doc, from, text };
                self.code.requests.insert(ticket, request);
            }
        }
    }
}
