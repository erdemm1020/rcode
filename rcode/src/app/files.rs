//! Opening, saving and closing documents.
use super::Focus;
use super::{App, Pending, PromptKind};
use crate::cli::FileArg;
use crate::images::is_image;
use crate::text::Document;
use crate::workspace::DocId;
use std::path::{Path, PathBuf};

impl App {
    /// Opens the command line arguments; the first file becomes active.
    pub fn open_args(&mut self, args: &[FileArg]) {
        // The session of a folder comes back first; the files asked for go on top.
        if let Some(folder) = args.iter().find(|a| a.path.is_dir()) {
            self.show_folder(&folder.path);
            self.restore_session(&folder.path);
        }
        let mut first = None;
        let mut folder = None;
        for arg in args {
            if arg.path.is_dir() {
                match folder {
                    None => folder = Some(&arg.path),
                    Some(_) => self.notify(&format!(
                        "Un seul dossier à la fois : {} ignoré",
                        arg.path.display()
                    )),
                }
            } else if self.open_path(&arg.path) {
                if let Some(line) = arg.line {
                    self.doc_mut().goto(line, arg.column.unwrap_or(1));
                }
                first.get_or_insert((self.view().doc, arg.path.clone()));
            }
        }
        if let Some((doc, _)) = &first {
            self.workspace.show(*doc);
        }
        if folder.is_some() {
            match first {
                Some((_, path)) => {
                    self.reveal_in_tree(&path);
                    self.focus = Focus::Editor;
                }
                None => {
                    if self.doc().path().is_none() {
                        self.focus = Focus::Explorer;
                    }
                }
            }
        }
        self.view.follow = true;
        self.sync_documents();
    }

    /// Activates `path`, opening it if needed. Folders go to the explorer and
    /// failures to the status bar. True when a file is now active.
    pub(super) fn open_path(&mut self, path: &Path) -> bool {
        if path.is_dir() {
            self.show_folder(path);
            return false;
        }
        self.activate(path, false)
    }

    /// Looks at a file in a temporary tab.
    pub(super) fn preview_path(&mut self, path: &Path) {
        self.activate(path, true);
    }

    fn activate(&mut self, path: &Path, preview: bool) -> bool {
        if let Some(doc) = self.workspace.find(path) {
            match preview {
                true => self.workspace.show_preview(doc),
                false => self.workspace.show(doc),
            }
        } else {
            let read = match is_image(path) {
                true if !path.is_file() => {
                    self.notify(&format!("Image introuvable : {}", path.display()));
                    return false;
                }
                true => Ok(Document::picture(path)),
                false => Document::open(path),
            };
            match read {
                Ok(doc) if preview => self.workspace.open_preview(doc),
                Ok(doc) => self.workspace.open(doc),
                Err(e) => {
                    self.notify(&format!("Impossible d'ouvrir {} : {e}", path.display()));
                    return false;
                }
            }
        }
        self.focus = Focus::Editor;
        self.view.follow = true;
        true
    }

    pub(super) fn save(&mut self) {
        if self.doc().is_read_only() {
            return self.notify("Document en lecture seule");
        }
        match self.doc().path().map(Path::to_path_buf) {
            None => self.ask(PromptKind::SaveAs),
            Some(path) if self.doc().changed_on_disk() => {
                self.ask(PromptKind::Confirm(Pending::Overwrite(path)));
            }
            Some(_) => {
                if !self.format_then_save() {
                    self.write(None);
                }
            }
        }
    }

    pub(super) fn save_to(&mut self, path: PathBuf) {
        if self.doc().path() == Some(&path) {
            self.save();
        } else if path.exists() {
            self.ask(PromptKind::Confirm(Pending::Overwrite(path)));
        } else {
            self.write(Some(path));
        }
    }

    /// Writes the active document, under a new name if given. No questions asked.
    pub(super) fn write(&mut self, new_path: Option<PathBuf>) {
        self.write_document(self.view().doc, new_path);
    }

    /// Writes an open document; one changed by someone else is left unsaved
    /// unless a new name was given or the user already said yes.
    pub(super) fn write_document(&mut self, id: DocId, new_path: Option<PathBuf>) {
        if id != self.view().doc && self.workspace.document(id).changed_on_disk() {
            return self.notify("Non enregistré : le fichier a changé sur le disque");
        }
        let doc = self.workspace.document_mut(id);
        let result = match new_path.filter(|p| doc.path() != Some(p)) {
            Some(path) => doc.save_as(&path),
            None => doc.save(),
        };
        let name = doc.path().map(Path::to_path_buf).unwrap_or_default();
        match result {
            Ok(()) => {
                let name = self.display_path(&name);
                self.notify(&format!("Enregistré : {name}"));
                self.refresh_tree();
                self.refresh_git();
                if let Some(path) = self.workspace.document(id).path().map(Path::to_path_buf) {
                    self.reload_config(&path);
                }
            }
            Err(e) => self.notify(&format!("Échec de l'enregistrement : {e}")),
        }
    }

    /// Saves every named document, except those changed by someone else.
    pub(super) fn save_all(&mut self) {
        let (mut saved, mut problems) = (0, Vec::new());
        for (_, doc) in self.workspace.documents_mut().filter(|d| d.1.is_modified()) {
            let Some(path) = doc.path().map(Path::to_path_buf) else {
                problems.push("un document sans nom".to_string());
                continue;
            };
            let name = path.display();
            if doc.changed_on_disk() {
                problems.push(format!("{name} a changé sur le disque"));
            } else if let Err(e) = doc.save() {
                problems.push(format!("{name} : {e}"));
            } else {
                saved += 1;
            }
        }
        self.notify(&format!("{saved} fichier(s) enregistré(s)"));
        for problem in problems {
            self.notify(&format!("Non enregistré : {problem}"));
        }
        self.refresh_tree();
        self.refresh_git();
    }

    pub(super) fn close(&mut self) {
        if self.workspace.closing_loses_changes() {
            self.ask(PromptKind::Confirm(Pending::Close));
        } else {
            self.workspace.close_tab();
            self.view.follow = true;
        }
    }

    pub(super) fn close_pane(&mut self) {
        self.focus = Focus::Editor;
        if self.workspace.pane_loses_changes() {
            self.ask(PromptKind::Confirm(Pending::ClosePane));
        } else {
            self.workspace.close_pane();
            self.view.follow = true;
        }
    }

    /// Quits without asking anything.
    pub(super) fn quit_now(&mut self) {
        self.quit = true;
    }

    /// Whether quitting now would lose modifications or stop a program.
    pub fn would_lose(&self) -> bool {
        self.workspace.unsaved() > 0 || self.terminals.busy() > 0
    }

    /// Opens what the system hands over (Finder, Dock). A folder comes back as
    /// it was left when nothing can be lost; otherwise everything is added to
    /// what is open.
    pub fn open_from_system(&mut self, paths: &[PathBuf]) {
        if !self.would_lose() && paths.iter().any(|p| p.is_dir()) {
            self.save_session();
            let args: Vec<FileArg> = paths
                .iter()
                .map(|p| FileArg { path: p.clone(), line: None, column: None })
                .collect();
            return self.open_args(&args);
        }
        for path in paths {
            self.open_path(path);
        }
        self.view.follow = true;
        self.sync_documents();
    }

    pub(super) fn request_quit(&mut self) {
        let (unsaved, running) = (self.workspace.unsaved(), self.terminals.busy());
        if unsaved > 0 || running > 0 {
            self.ask(PromptKind::Confirm(Pending::Quit { unsaved, running }));
        } else {
            self.quit = true;
        }
    }

    pub(super) fn confirmed(&mut self, pending: Pending) {
        match pending {
            Pending::Quit { .. } => self.quit = true,
            Pending::CloseTerminal(id) => self.remove_terminal(id),
            Pending::Close => self.workspace.close_tab(),
            Pending::ClosePane => self.workspace.close_pane(),
            Pending::Overwrite(path) => self.write(Some(path)),
            Pending::Delete(path) => self.delete(&path),
        }
        self.view.follow = true;
    }
}
