//! Information about what is under the pointer or the cursor: what the server
//! says about a name, and the problems found there.
use super::code::Request;
use super::{App, Message};
use crate::lsp::{Ask, Said};
use crate::workspace::{DocId, PaneId};
use ratatui::crossterm::event::MouseEvent;
use std::ops::Range;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

/// How long the pointer rests before information is asked for.
const REST: Duration = Duration::from_millis(450);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum InfoKind {
    Text,
    Code,
    Error,
    Warning,
}

pub struct InfoLine {
    pub text: String,
    pub kind: InfoKind,
}

/// What is being asked about.
#[derive(Clone)]
pub struct Subject {
    pub pane: PaneId,
    pub doc: DocId,
    revision: u64,
    pos: usize,
    pub range: Range<usize>,
    /// Asked with a key: silence would look like a failure.
    by_hand: bool,
}

pub struct Info {
    pub subject: Subject,
    pub lines: Vec<InfoLine>,
}

#[derive(Default)]
pub(super) struct State {
    shown: Option<Info>,
    /// What the pointer rests on, or what was asked about.
    wanted: Option<Subject>,
    /// Number of the last rest; the thread reports it once it has lasted.
    rest: u64,
    timer: Option<Sender<u64>>,
}

/// Reports the last number received once nothing newer arrives for a while.
fn timer(messages: Sender<Message>) -> Sender<u64> {
    let (sender, numbers) = channel::<u64>();
    thread::spawn(move || {
        while let Ok(mut number) = numbers.recv() {
            loop {
                match numbers.recv_timeout(REST) {
                    Ok(newer) => number = newer,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            if messages.send(Message::Rested(number)).is_err() {
                return;
            }
        }
    });
    sender
}

impl App {
    pub fn info(&self) -> Option<&Info> {
        self.info.shown.as_ref()
    }

    pub(super) fn close_info(&mut self) {
        (self.info.shown, self.info.wanted) = (None, None);
        // A rest under way is no longer awaited.
        self.info.rest += 1;
    }

    pub(super) fn start_info(&mut self, messages: Sender<Message>) {
        self.info.timer = Some(timer(messages));
    }

    /// The pointer is over char `pos` of the text of a pane, no button held.
    pub(super) fn rest_on(&mut self, under: Option<(PaneId, usize)>) {
        let subject = under.and_then(|(pane, pos)| self.subject(pane, pos, false));
        let Some(subject) = subject.filter(|_| self.config.lsp.hover) else {
            return self.close_info();
        };
        let same = |s: &Subject| {
            (s.pane, s.doc, s.revision) == (subject.pane, subject.doc, subject.revision)
                && s.range == subject.range
        };
        if self.info.wanted.as_ref().is_some_and(same)
            || self.info.shown.as_ref().is_some_and(|i| same(&i.subject))
        {
            return;
        }
        self.close_info();
        self.info.wanted = Some(subject);
        if let Some(timer) = &self.info.timer {
            // Fails only while quitting.
            let _ = timer.send(self.info.rest);
        }
    }

    /// A name or a problem at `pos`.
    fn subject(&self, pane: PaneId, pos: usize, by_hand: bool) -> Option<Subject> {
        let shown = self.workspace.pane_by_id(pane)?;
        let doc = shown.views.get(shown.active)?.doc;
        let target = self.workspace.document(doc);
        let problem = || {
            let found = self.problems(doc).into_iter().find(|p| p.range.contains(&pos));
            found.map(|p| p.range)
        };
        let range = target.word_at(pos).or_else(problem);
        let range = range.or_else(|| by_hand.then_some(pos..pos))?;
        let revision = target.revision();
        Some(Subject { pane, doc, revision, pos, range, by_hand })
    }

    /// The pointer has rested long enough.
    pub(super) fn rested(&mut self, number: u64) {
        if number == self.info.rest {
            self.ask_info();
        }
    }

    /// Information about the cursor, asked with a key.
    pub(super) fn show_info(&mut self) {
        self.close_info();
        let (pane, pos) = (self.workspace.active_pane(), self.doc().cursor());
        self.info.wanted = self.subject(pane, pos, true);
        self.ask_info();
    }

    fn ask_info(&mut self) {
        let Some(subject) = self.info.wanted.clone() else { return };
        self.sync_documents();
        let target = self.workspace.document(subject.doc);
        match self.code.manager.request(subject.doc, Ask::Info, target.rope(), subject.pos) {
            Ok(ticket) => {
                self.code.requests.retain(|_, r| !matches!(r, Request::Info));
                self.code.requests.insert(ticket, Request::Info);
            }
            // Without a server, the problems there are still worth saying.
            Err(e) => self.information(Vec::new(), Some(e)),
        }
    }

    /// Shows what was learnt about the wanted subject.
    pub(super) fn information(&mut self, said: Vec<Said>, failure: Option<&str>) {
        let Some(subject) = self.info.wanted.take() else { return };
        if !self.workspace.is_open(subject.doc)
            || self.workspace.document(subject.doc).revision() != subject.revision
        {
            return;
        }
        let at = subject.pos;
        let mut lines: Vec<InfoLine> = self
            .problems(subject.doc)
            .into_iter()
            .filter(|p| p.range.contains(&at) || subject.range.contains(&p.range.start))
            .flat_map(|p| {
                let kind = if p.severity == 1 { InfoKind::Error } else { InfoKind::Warning };
                let text: Vec<String> = p.message.lines().map(str::to_string).collect();
                text.into_iter().map(move |text| InfoLine { text, kind })
            })
            .collect();
        if !lines.is_empty() && !said.is_empty() {
            lines.push(InfoLine { text: String::new(), kind: InfoKind::Text });
        }
        lines.extend(said.into_iter().map(|(code, text)| {
            let kind = if code { InfoKind::Code } else { InfoKind::Text };
            InfoLine { text, kind }
        }));
        match lines.is_empty() {
            true if subject.by_hand => {
                self.notify(failure.unwrap_or("Aucune information ici"));
            }
            true => {}
            false => self.info.shown = Some(Info { subject, lines }),
        }
    }

    /// Called by the UI once it has placed the popup.
    pub fn set_info_area(&mut self, area: ratatui::layout::Rect) {
        self.view.screen.info = area;
    }

    /// Where on screen the subject of the information starts.
    pub fn info_anchor(&self) -> Option<(u16, u16)> {
        let subject = &self.info.shown.as_ref()?.subject;
        let pane = self.workspace.pane_by_id(subject.pane)?;
        pane.views.get(pane.active).filter(|v| v.doc == subject.doc)?;
        self.cell_of(self.pane_area(subject.pane)?, subject.range.start)
    }

    /// True when the pointer is over the popup: it stays.
    pub(super) fn over_info(&self, event: &MouseEvent) -> bool {
        self.info.shown.is_some() && self.screen().info.contains((event.column, event.row).into())
    }
}
