//! Quick fixes: what the server proposes for the text at the cursor.
use super::App;
use super::code::Request;
use crate::action::Action;
use crate::lsp::position::Encoding;
use crate::lsp::{Ask, CodeAction};
use crate::workspace::DocId;

/// The proposals listed in the menu.
pub(super) struct Fixes {
    doc: DocId,
    actions: Vec<CodeAction>,
    encoding: Encoding,
    /// The revision of every document when they were asked.
    revisions: Vec<(DocId, u64)>,
}

impl App {
    pub(super) fn quick_fix(&mut self) {
        self.sync_documents();
        let revisions = self.revisions();
        let doc = self.view().doc;
        let target = self.workspace.document(doc);
        let selected = target.selection().unwrap_or(target.cursor()..target.cursor());
        let ask = Ask::Actions(selected.end);
        match self.code.manager.request(doc, ask, target.rope(), selected.start) {
            Ok(ticket) => {
                self.code.requests.insert(ticket, Request::Actions { doc, revisions });
            }
            Err(e) => self.notify(e),
        }
    }

    pub(super) fn revisions(&mut self) -> Vec<(DocId, u64)> {
        self.workspace.documents_mut().map(|(id, d)| (id, d.revision())).collect()
    }

    pub(super) fn fixes_arrived(
        &mut self,
        ticket: u64,
        actions: Vec<CodeAction>,
        encoding: Encoding,
    ) {
        let Some(Request::Actions { doc, revisions }) = self.code.requests.remove(&ticket) else {
            return;
        };
        if doc != self.view().doc {
            return;
        }
        if actions.is_empty() {
            return self.notify("Aucune correction proposée ici");
        }
        let rows = actions
            .iter()
            .enumerate()
            .map(|(i, a)| (a.title.lines().next().unwrap_or("").to_string(), Action::ApplyFix(i)))
            .collect();
        self.fixes = Some(Fixes { doc, actions, encoding, revisions });
        self.list_menu(rows);
    }

    pub(super) fn apply_fix(&mut self, index: usize) {
        let Some(mut fixes) = self.fixes.take() else { return };
        if index >= fixes.actions.len() {
            return;
        }
        let action = fixes.actions.swap_remove(index);
        if let Some(edit) = action.edit {
            self.apply_changes(edit, fixes.encoding, &fixes.revisions, ("Correction", "Corrigé"));
        }
        let Some(command) = action.command else { return };
        if !self.workspace.is_open(fixes.doc) {
            return;
        }
        self.sync_documents();
        let target = self.workspace.document(fixes.doc);
        let ask = Ask::Command(command);
        match self.code.manager.request(fixes.doc, ask, target.rope(), target.cursor()) {
            Ok(ticket) => {
                self.code.requests.insert(ticket, Request::Command);
            }
            Err(e) => self.notify(e),
        }
    }
}
