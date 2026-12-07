//! Branch, changed files, gutter marks and diffs.
use super::App;
use crate::action::Action;
use crate::git::{Change, FileState, Job, Reply, Status};
use crate::workspace::DocId;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Larger files are not compared.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// The repository is looked at again after this many ticks.
const TICKS: u32 = 3;

#[derive(Default)]
struct Marks {
    /// Revision of the text they describe.
    revision: Option<u64>,
    list: Vec<(usize, Change)>,
    waiting: bool,
}

#[derive(Default)]
pub(super) struct Git {
    pub worker: crate::git::Worker,
    status: Option<Status>,
    asking_status: bool,
    /// Something changed while the status was being computed.
    ask_again: bool,
    /// Committed text per file; `None`: nothing to compare with.
    bases: HashMap<PathBuf, Option<Arc<String>>>,
    asked: HashSet<PathBuf>,
    /// Changes when the commit does, so that late answers are dropped.
    generation: u64,
    marks: HashMap<DocId, Marks>,
    /// Diffs requested and not yet shown.
    views: usize,
    ticks: u32,
}

impl Git {
    pub fn send(&self, job: Job) -> bool {
        self.worker.send(job)
    }

    /// A text to show in a tab was asked for.
    pub fn expect_view(&mut self) {
        self.views += 1;
    }

    /// Forgets everything but the thread, as when Git is turned off.
    pub fn clear(&mut self) {
        let worker = std::mem::take(&mut self.worker);
        // Late answers belong to another generation.
        *self = Git { worker, generation: self.generation + 1, ..Git::default() };
    }
}

impl App {
    /// The current branch, inside a repository.
    pub fn branch(&self) -> Option<&str> {
        self.git.status.as_ref().map(|s| s.branch.as_str())
    }

    pub fn git_status(&self) -> Option<&Status> {
        self.git.status.as_ref()
    }

    pub fn file_state(&self, path: &Path) -> Option<FileState> {
        self.git.status.as_ref()?.state(path)
    }

    /// Lines changed since the last commit.
    pub fn git_marks(&self, doc: DocId) -> &[(usize, Change)] {
        self.git.marks.get(&doc).map_or(&[], |m| &m.list)
    }

    /// True while an answer from git is expected.
    pub fn git_busy(&self) -> bool {
        let git = &self.git;
        git.asking_status
            || self.git_panel.as_ref().is_some_and(|p| p.busy)
            || !git.asked.is_empty()
            || git.views > 0
            || git.marks.values().any(|m| m.waiting)
    }

    pub(super) fn refresh_git(&mut self) {
        if !self.config.git.enabled {
            return;
        }
        if self.git.asking_status {
            self.git.ask_again = true;
            return;
        }
        let root = self.project_root();
        self.git.asking_status = self.git.worker.send(Job::Status(root));
    }

    pub(super) fn tick_git(&mut self) {
        self.git.ticks += 1;
        if self.git.ticks >= TICKS {
            self.git.ticks = 0;
            self.refresh_git();
        }
    }

    /// Asks for what is missing or outdated in the gutter of the open documents.
    pub(super) fn sync_git(&mut self) {
        if !self.config.git.enabled {
            return;
        }
        let git = &mut self.git;
        for (id, doc) in self.workspace.documents_mut() {
            let Some(path) = doc.path().filter(|_| !doc.is_image()) else { continue };
            if doc.rope().len_bytes() > MAX_BYTES {
                continue;
            }
            match git.bases.get(path) {
                None => {
                    if !git.asked.contains(path) {
                        let (file, generation) = (path.to_path_buf(), git.generation);
                        if git.worker.send(Job::Base { file, generation }) {
                            git.asked.insert(path.to_path_buf());
                        }
                    }
                }
                Some(None) => {
                    git.marks.remove(&id);
                }
                Some(Some(base)) => {
                    let marks = git.marks.entry(id).or_default();
                    if !marks.waiting && marks.revision != Some(doc.revision()) {
                        marks.waiting = git.worker.send(Job::Marks {
                            doc: id,
                            revision: doc.revision(),
                            base: base.clone(),
                            text: doc.rope().clone(),
                        });
                    }
                }
            }
        }
        let workspace = &self.workspace;
        git.marks.retain(|&id, _| workspace.is_open(id));
    }

    pub(super) fn git_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Status(status) => {
                self.git.asking_status = false;
                let head =
                    |s: &Option<Status>| s.as_ref().map(|s| (s.root.clone(), s.head.clone()));
                if head(&status) != head(&self.git.status) {
                    // Another commit: every comparison starts again.
                    self.git.generation += 1;
                    self.git.bases.clear();
                    self.git.asked.clear();
                    self.git.marks.clear();
                }
                self.git.status = status;
                if std::mem::take(&mut self.git.ask_again) {
                    self.refresh_git();
                }
            }
            Reply::Base { file, generation, content } => {
                if generation == self.git.generation {
                    self.git.asked.remove(&file);
                    self.git.bases.insert(file, content);
                }
            }
            Reply::Marks { doc, revision, marks } => {
                if let Some(entry) = self.git.marks.get_mut(&doc)
                    && entry.waiting
                {
                    *entry = Marks { revision: Some(revision), list: marks, waiting: false };
                }
            }
            Reply::Changes { found, failed } => self.changes_arrived(found, failed),
            Reply::Committed(result) => self.committed(result),
            Reply::View { title, text } => {
                self.git.views = self.git.views.saturating_sub(1);
                match text {
                    Ok(text) if text.is_empty() => self.notify("Aucune différence"),
                    Ok(text) => {
                        self.workspace.show_diff(&title, &text);
                        self.focus_editor();
                    }
                    Err(e) => self.notify(&format!("Git : {e}")),
                }
            }
        }
    }

    pub(super) fn git_action(&mut self, action: Action) {
        if !self.config.git.enabled || self.git.status.is_none() {
            return self.notify("Pas de dépôt Git ici");
        }
        match action {
            Action::GitDiffProject => {
                let root = self.project_root();
                if self.git.worker.send(Job::ProjectDiff(root)) {
                    self.git.views += 1;
                }
            }
            Action::GitDiffFile => self.ask_file_diff(),
            Action::NextChange | Action::PrevChange => {
                self.jump_change(action == Action::NextChange);
            }
            _ => {}
        }
    }

    fn ask_file_diff(&mut self) {
        let doc = self.doc();
        let Some(path) = doc.path() else {
            return self.notify("Pas de fichier à comparer");
        };
        let Some(Some(base)) = self.git.bases.get(path) else {
            return self.notify("Rien à comparer pour ce fichier");
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let job = Job::FileDiff { name, base: base.clone(), text: doc.rope().clone() };
        if self.git.worker.send(job) {
            self.git.views += 1;
        }
    }

    /// Goes to the first line of the next or previous block of changes.
    fn jump_change(&mut self, forward: bool) {
        let marks = self.git_marks(self.view().doc);
        let starts: Vec<usize> = marks
            .iter()
            .enumerate()
            .filter(|&(i, &(line, _))| i == 0 || marks[i - 1].0 + 1 < line)
            .map(|(_, &(line, _))| line)
            .collect();
        let here = self.doc().line_of(self.doc().cursor());
        let found = match forward {
            true => starts.iter().find(|&&l| l > here).or(starts.first()),
            false => starts.iter().rfind(|&&l| l < here).or(starts.last()),
        };
        match found {
            Some(&line) => {
                self.doc_mut().goto(line + 1, 1);
                self.view.follow = true;
            }
            None => self.notify("Aucun changement"),
        }
    }
}
