//! Renaming a symbol across files.
use super::code::{Request, ranges};
use super::{App, PromptKind};
use crate::lsp::position::Encoding;
use crate::lsp::{Ask, TextChange, WorkspaceEdit};
use crate::text::Document;
use crate::workspace::{DocId, identity};
use std::collections::BTreeMap;
use std::path::PathBuf;

impl App {
    pub(super) fn ask_symbol_name(&mut self) {
        self.sync_documents();
        if let Err(e) = self.code.manager.check(self.view().doc) {
            return self.notify(e);
        }
        let doc = self.doc();
        let cursor = doc.cursor();
        let (start, end) = (doc.identifier_start(cursor), doc.identifier_end(cursor));
        if start == end {
            return self.notify("Aucun symbole sous le curseur");
        }
        let name = doc.rope().slice(start..end).to_string();
        self.ask(PromptKind::RenameSymbol(cursor));
        self.prefill(name);
    }

    pub(super) fn rename_symbol(&mut self, cursor: usize, name: String) {
        self.sync_documents();
        let revisions: Vec<(DocId, u64)> =
            self.workspace.documents_mut().map(|(id, d)| (id, d.revision())).collect();
        let id = self.view().doc;
        let doc = self.workspace.document(id);
        match self.code.manager.request(id, Ask::Rename(name), doc.rope(), cursor) {
            Ok(ticket) => {
                self.code.requests.insert(ticket, Request::Rename { revisions });
            }
            Err(e) => self.notify(e),
        }
    }

    /// Changes every file, or none. Nothing is written to the disk. `words`
    /// name the operation: what failed, and what was done.
    pub(super) fn apply_changes(
        &mut self,
        edit: WorkspaceEdit,
        encoding: Encoding,
        revisions: &[(DocId, u64)],
        words: (&str, &str),
    ) {
        let (what, done) = words;
        let files = match edit {
            Ok(files) => files,
            Err(e) => return self.notify(&format!("{what} impossible : {e}")),
        };
        let moved = revisions.iter().any(|&(id, revision)| {
            self.workspace.is_open(id) && self.workspace.document(id).revision() != revision
        });
        if moved {
            return self
                .notify(&format!("Texte modifié entre-temps : {} abandonné", what.to_lowercase()));
        }
        let mut merged: BTreeMap<PathBuf, Vec<TextChange>> = BTreeMap::new();
        for (path, changes) in files {
            merged.entry(identity(&path)).or_default().extend(changes);
        }
        // Prepare everything before touching anything.
        let mut plan = Vec::new();
        for (path, changes) in merged.into_iter().filter(|f| !f.1.is_empty()) {
            let (open, new) = match self.workspace.find(&path) {
                Some(id) => (Some(id), None),
                None => match path.is_file().then(|| Document::open(&path)) {
                    Some(Ok(doc)) => (None, Some(doc)),
                    _ => {
                        let name = self.short_path(&path);
                        return self.notify(&format!("{what} impossible : {name} illisible"));
                    }
                },
            };
            let rope = match (&new, open) {
                (Some(doc), _) => doc.rope(),
                (None, Some(id)) => self.workspace.document(id).rope(),
                (None, None) => continue,
            };
            let Some(edits) = ranges(rope, &changes, encoding) else {
                return self.notify(&format!("{what} impossible : modifications incohérentes"));
            };
            plan.push((open, new, edits));
        }
        let (files, count) = (plan.len(), plan.iter().map(|p| p.2.len()).sum::<usize>());
        for (open, new, edits) in plan {
            if let Some(id) = open {
                self.workspace.document_mut(id).apply_edits(edits, None);
            } else if let Some(mut doc) = new {
                doc.apply_edits(edits, None);
                self.workspace.add_background(doc);
            }
        }
        self.view.follow = true;
        self.notify(&match count {
            0 => format!("{what} : rien à changer"),
            _ => {
                format!("{done} : {count} changement(s) dans {files} fichier(s), non enregistré(s)")
            }
        });
    }
}
