//! Formatting a document with its language server, on request or before saving.
use super::App;
use super::code::{Request, ranges};
use crate::lsp::position::Encoding;
use crate::lsp::{Ask, TextChange};
use crate::workspace::DocId;

/// Seconds-long ticks a save waits for the server.
const PATIENCE: u8 = 3;

/// A save waiting for its document to be formatted.
pub(super) struct Waiting {
    ticket: u64,
    doc: DocId,
    ticks: u8,
}

impl App {
    /// Asks for the formatting of the focused document; `save` it afterwards.
    fn ask_format(&mut self, save: bool) -> Result<(), &'static str> {
        self.sync_documents();
        let doc = self.view().doc;
        let target = self.workspace.document(doc);
        if target.is_read_only() {
            return Err("Document en lecture seule");
        }
        let ask = Ask::Format { tab_size: target.tab_width, spaces: target.insert_spaces };
        let ticket = self.code.manager.request(doc, ask, target.rope(), 0)?;
        let revision = target.revision();
        self.code.requests.insert(ticket, Request::Format { doc, revision, save });
        if save {
            self.formatting = Some(Waiting { ticket, doc, ticks: 0 });
        }
        Ok(())
    }

    pub(super) fn format_document(&mut self) {
        if let Err(e) = self.ask_format(false) {
            self.notify(e);
        }
    }

    /// True when the save of the focused document now waits for the server.
    pub(super) fn format_then_save(&mut self) -> bool {
        if !self.config.editor.format_on_save {
            return false;
        }
        // Asked again while waiting: save at once.
        if self.formatting.as_ref().is_some_and(|w| w.doc == self.view().doc) {
            self.formatting = None;
            return false;
        }
        let waiting = self.ask_format(true).is_ok();
        if waiting {
            self.notify("Formatage avant enregistrement…");
        }
        waiting
    }

    pub(super) fn formatted(
        &mut self,
        ticket: u64,
        changes: Vec<TextChange>,
        encoding: Encoding,
        failed: Option<String>,
    ) {
        let Some(Request::Format { doc, revision, save }) = self.code.requests.remove(&ticket)
        else {
            return;
        };
        let waited = self.formatting.as_ref().is_some_and(|w| w.ticket == ticket);
        // The file has been saved without us: leave its text alone.
        if (save && !waited) || !self.workspace.is_open(doc) {
            return;
        }
        let target = self.workspace.document_mut(doc);
        let unchanged = target.revision() == revision;
        let edits =
            ranges(target.rope(), &changes, encoding).filter(|e| unchanged && !e.is_empty());
        let applied = edits.is_some();
        if let Some(edits) = edits {
            target.apply_edits(edits, None);
            self.view.follow = true;
        }
        if save {
            self.formatting = None;
            self.status.clear();
            self.write_document(doc, None);
        }
        match failed {
            Some(reason) => self.notify(&format!("Formatage impossible : {reason}")),
            None if !save && !unchanged => self.notify("Texte modifié entre-temps : non formaté"),
            None if !save => self.notify(if applied { "Formaté" } else { "Rien à formater" }),
            None => {}
        }
    }

    /// A server that stays silent must not keep a file unsaved.
    pub(super) fn formatting_tick(&mut self) -> bool {
        let Some(waiting) = self.formatting.as_mut() else { return false };
        waiting.ticks += 1;
        if waiting.ticks < PATIENCE {
            return false;
        }
        let (ticket, doc) = (waiting.ticket, waiting.doc);
        self.formatting = None;
        self.code.requests.remove(&ticket);
        if self.workspace.is_open(doc) {
            self.status.clear();
            self.write_document(doc, None);
            self.notify("sans formatage : le serveur ne répond pas");
        }
        true
    }
}
