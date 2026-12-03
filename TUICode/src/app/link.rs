//! Ctrl (or Alt) held over a name or a path: underline it when it leads
//! somewhere, so that a click goes there.
use super::code::Request;
use super::{App, PaneArea};
use crate::lsp::Ask;
use crate::project::{Found, Purpose, choose};
use crate::workspace::{DocId, PaneId, identity};
use ratatui::crossterm::event::{KeyModifiers, MouseEvent};
use std::ops::Range;

/// Whose answer is awaited.
#[derive(Clone, Copy, PartialEq)]
enum Awaited {
    Server(u64),
    Search(u64),
    Nothing,
}

/// What is under the pointer.
pub(super) struct Link {
    pane: PaneId,
    doc: DocId,
    revision: u64,
    /// The char under the pointer when asked.
    pos: usize,
    /// What gets underlined.
    range: Range<usize>,
    awaited: Awaited,
    found: bool,
}

impl App {
    /// Where to underline: a pane and chars of the document it shows.
    pub fn link(&self) -> Option<(PaneId, Range<usize>)> {
        let link = self.link.as_ref().filter(|l| l.found)?;
        let shown = self.workspace.pane_by_id(link.pane)?;
        let current = shown.views.get(shown.active)?.doc == link.doc
            && self.workspace.document(link.doc).revision() == link.revision;
        current.then(|| (link.pane, link.range.clone()))
    }

    /// The pointer moved, with or without the keys that make links.
    pub(super) fn point_at(&mut self, event: MouseEvent) {
        let held = event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let window = self.settings.is_some() || self.market().is_some() || self.git_panel.is_some();
        let modal = self.menu.is_some() || window;
        let busy = modal || self.palette.is_some() || self.prompt.is_some();
        if !held {
            // A plain pointer resting somewhere asks what is there.
            self.link = None;
            if self.over_info(&event) {
                return;
            }
            let quiet = !busy && self.popup.is_none();
            let under = quiet.then(|| self.text_under(event)).flatten();
            return self.rest_on(under.map(|(area, pos)| (area.pane, pos)));
        }
        self.close_info();
        let Some((area, pos)) = (!busy).then(|| self.text_under(event)).flatten() else {
            self.link = None;
            return;
        };
        let Some(shown) = self.workspace.pane_by_id(area.pane) else { return };
        let doc = shown.views[shown.active].doc;
        let target = self.workspace.document(doc);
        let revision = target.revision();
        let word = target.word_at(pos);
        let path = self.file_named_at(doc, pos).map(|p| p.0);
        let Some(range) = word.clone().or_else(|| path.clone()) else {
            self.link = None;
            return;
        };
        // Still on what was asked about.
        if self.link.as_ref().is_some_and(|l| {
            (l.pane, l.doc, l.revision) == (area.pane, doc, revision) && l.range.contains(&pos)
        }) {
            return;
        }
        let pane = area.pane;
        let awaited = Awaited::Nothing;
        self.link = Some(Link { pane, doc, revision, pos, range, awaited, found: false });
        let asked = word.and_then(|word| self.ask_about(doc, word.start));
        match asked {
            Some(ticket) => self.await_answer(Awaited::Server(ticket)),
            None => self.link_without_server(),
        }
    }

    fn ask_about(&mut self, doc: DocId, pos: usize) -> Option<u64> {
        self.sync_documents();
        let target = self.workspace.document(doc);
        // Without a server there is no answer, and nothing worth saying.
        let ticket = self.code.manager.request(doc, Ask::Hover, target.rope(), pos).ok()?;
        self.code.requests.retain(|_, r| !matches!(r, Request::Hover));
        self.code.requests.insert(ticket, Request::Hover);
        Some(ticket)
    }

    fn await_answer(&mut self, awaited: Awaited) {
        if let Some(link) = self.link.as_mut() {
            link.awaited = awaited;
        }
    }

    /// A path leading to a file is a link at once; a name has to be looked for.
    fn link_without_server(&mut self) {
        let Some((doc, pos)) = self.link.as_ref().map(|l| (l.doc, l.pos)) else { return };
        if let Some((range, _)) = self.file_named_at(doc, pos) {
            if let Some(link) = self.link.as_mut() {
                (link.range, link.found, link.awaited) = (range, true, Awaited::Nothing);
            }
            return;
        }
        let awaited = self.look_up(Purpose::Hover, doc, pos);
        self.await_answer(awaited.map_or(Awaited::Nothing, Awaited::Search));
    }

    /// The pane and the char of its text under the pointer.
    fn text_under(&self, event: MouseEvent) -> Option<(PaneArea, usize)> {
        let at = (event.column, event.row).into();
        let screen = self.screen();
        let area = screen.panes.iter().find(|p| p.text.contains(at))?.clone();
        event.column.checked_sub(area.text.x + area.gutter)?;
        let row = usize::from(event.row - area.text.y);
        // Nothing is under the pointer below the text.
        (row < self.text_rows(&area).len())
            .then(|| self.position_at(&area, event.column, row as isize))
            .map(|pos| (area, pos))
    }

    /// The server says whether it knows a definition.
    pub(super) fn link_answer(&mut self, ticket: u64, found: bool) {
        let waiting = self.link.as_ref().is_some_and(|l| l.awaited == Awaited::Server(ticket));
        if !waiting {
            return;
        }
        match found {
            true => {
                if let Some(link) = self.link.as_mut() {
                    link.found = true;
                }
            }
            false => self.link_without_server(),
        }
    }

    /// True when these places answer the pointer.
    pub(super) fn link_found(&mut self, found: &Found) -> bool {
        let ticket = Awaited::Search(found.ticket);
        let Some(link) = self.link.as_ref().filter(|l| l.awaited == ticket) else { return false };
        let target = self.workspace.document(link.doc);
        let Some(from) = target.path().map(identity) else { return true };
        let line = target.line_of(link.pos.min(target.rope().len_chars()));
        let leads = !choose(found.places.clone(), &from, line).is_empty();
        if let Some(link) = self.link.as_mut() {
            link.found = leads;
        }
        true
    }
}
