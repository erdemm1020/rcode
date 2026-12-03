//! Ctrl (or Alt) held over a name: underline it when the server knows where it
//! is defined, so that a click goes there.
use super::code::Request;
use super::{App, PaneArea};
use crate::lsp::Ask;
use crate::workspace::{DocId, PaneId};
use ratatui::crossterm::event::{KeyModifiers, MouseEvent};
use std::ops::Range;

/// The name under the pointer.
pub(super) struct Link {
    pane: PaneId,
    doc: DocId,
    revision: u64,
    word: Range<usize>,
    ticket: u64,
    /// The server has a definition for it.
    found: bool,
}

impl App {
    /// Where to underline: a pane and chars of the document it shows.
    pub fn link(&self) -> Option<(PaneId, Range<usize>)> {
        let link = self.link.as_ref().filter(|l| l.found)?;
        let shown = self.workspace.pane_by_id(link.pane)?;
        let current = shown.views.get(shown.active)?.doc == link.doc
            && self.workspace.document(link.doc).revision() == link.revision;
        current.then(|| (link.pane, link.word.clone()))
    }

    /// The pointer moved, with or without the keys that make links.
    pub(super) fn point_at(&mut self, event: MouseEvent) {
        let held = event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let busy = self.palette.is_some() || self.prompt.is_some();
        let Some((area, pos)) = (held && !busy).then(|| self.text_under(event)).flatten() else {
            self.link = None;
            return;
        };
        let Some(shown) = self.workspace.pane_by_id(area.pane) else { return };
        let doc = shown.views[shown.active].doc;
        let target = self.workspace.document(doc);
        let revision = target.revision();
        let Some(word) = target.word_at(pos) else {
            self.link = None;
            return;
        };
        let same =
            |l: &Link| (l.pane, l.doc, l.revision, &l.word) == (area.pane, doc, revision, &word);
        if self.link.as_ref().is_some_and(same) {
            return;
        }
        self.link = None;
        self.sync_documents();
        let target = self.workspace.document(doc);
        // Without a server there is simply no link: nothing worth saying.
        let Ok(ticket) = self.code.manager.request(doc, Ask::Hover, target.rope(), word.start)
        else {
            return;
        };
        self.code.requests.retain(|_, r| !matches!(r, Request::Hover));
        self.code.requests.insert(ticket, Request::Hover);
        let pane = area.pane;
        self.link = Some(Link { pane, doc, revision, word, ticket, found: false });
    }

    /// The pane and the char of its text under the pointer.
    fn text_under(&self, event: MouseEvent) -> Option<(PaneArea, usize)> {
        let at = (event.column, event.row).into();
        let screen = self.screen();
        let area = screen.panes.iter().find(|p| p.text.contains(at))?.clone();
        let shown = self.workspace.pane_by_id(area.pane)?;
        let view = shown.views.get(shown.active)?;
        let doc = self.workspace.document(view.doc);
        let x = event.column.checked_sub(area.text.x + area.gutter)?;
        let line = view.top + usize::from(event.row - area.text.y);
        let pos = (line < doc.rope().len_lines())
            .then(|| doc.pos_at_visual(line, usize::from(x) + view.left))?;
        Some((area, pos))
    }

    pub(super) fn link_answer(&mut self, ticket: u64, found: bool) {
        if let Some(link) = self.link.as_mut().filter(|l| l.ticket == ticket) {
            link.found = found;
        }
    }
}
