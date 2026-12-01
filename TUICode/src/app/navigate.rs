//! Jumping around: places, lists of results and diagnostics.
use super::{App, Item, Target};
use crate::lsp::Location;
use crate::lsp::position::{Encoding, Position, from_position, to_position};
use crate::workspace::identity;
use ropey::Rope;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Results listed at most, and the largest file read to preview them.
const MAX_PLACES: usize = 500;
const MAX_PREVIEW: u64 = 1024 * 1024;
const MAX_JUMPS: usize = 100;

impl App {
    pub(super) fn jump(&mut self, path: &Path, position: Position, encoding: Encoding) {
        let from = self.doc().path().map(|p| (p.to_path_buf(), self.doc().cursor()));
        if !self.open_path(path) {
            return;
        }
        if let Some(from) = from {
            self.code.jumps.push(from);
            if self.code.jumps.len() > MAX_JUMPS {
                self.code.jumps.remove(0);
            }
        }
        let pos = from_position(self.doc().rope(), position, encoding);
        self.doc_mut().set_cursor(pos, false);
    }

    pub(super) fn go_back(&mut self) {
        match self.code.jumps.pop() {
            Some((path, cursor)) => {
                if self.open_path(&path) {
                    self.doc_mut().set_cursor(cursor, false);
                }
            }
            None => self.notify("Aucun saut précédent"),
        }
    }

    /// Short form of a path for lists: relative to the opened folder, the
    /// current one, or that of the focused file.
    pub(super) fn short_path(&self, path: &Path) -> String {
        let opened = self.tree.as_ref().map(|t| t.root().to_path_buf());
        let current = std::env::current_dir().ok();
        let beside = self.doc().path().and_then(Path::parent).map(Path::to_path_buf);
        [opened, current, beside]
            .into_iter()
            .flatten()
            .find_map(|base| path.strip_prefix(identity(&base)).ok())
            .unwrap_or(path)
            .display()
            .to_string()
    }

    pub(super) fn list_places(&mut self, mut places: Vec<Location>, encoding: Encoding) {
        places.sort_by(|a, b| (&a.path, a.position).cmp(&(&b.path, b.position)));
        places.truncate(MAX_PLACES);
        let mut files: HashMap<PathBuf, Option<Rope>> = HashMap::new();
        let items = places
            .into_iter()
            .map(|place| {
                let text = files.entry(place.path.clone()).or_insert_with(|| {
                    if let Some(id) = self.workspace.find(&place.path) {
                        return Some(self.workspace.document(id).rope().clone());
                    }
                    let small = place.path.metadata().is_ok_and(|m| m.len() <= MAX_PREVIEW);
                    let read = || std::fs::read_to_string(&place.path).ok();
                    small.then(read).flatten().map(|t| Rope::from_str(&t))
                });
                let line = place.position.line;
                let preview = text
                    .as_ref()
                    .filter(|t| line < t.len_lines())
                    .map(|t| t.line(line).chars().take(200).collect::<String>())
                    .unwrap_or_default();
                let label = format!("{}:{}", self.short_path(&place.path), line + 1);
                let target = Target::Place { path: place.path, position: place.position, encoding };
                Item::new(label, preview.trim().to_string(), target)
            })
            .collect();
        self.open_list(items);
    }

    pub(super) fn list_diagnostics(&mut self) {
        let mut found: Vec<(PathBuf, Position, Encoding, u8, String)> = self
            .code
            .manager
            .all_diagnostics()
            .map(|(path, d, encoding)| {
                (path.to_path_buf(), d.start, encoding, d.severity, d.message.clone())
            })
            .collect();
        // Without a server, the syntax errors of the current file.
        let doc = self.view().doc;
        if self.code.manager.diagnostics(doc).is_none()
            && let Some(path) = self.doc().path()
        {
            for p in self.problems(doc) {
                let at = to_position(self.doc().rope(), p.range.start, Encoding::Utf8);
                found.push((path.to_path_buf(), at, Encoding::Utf8, p.severity, p.message));
            }
        }
        if found.is_empty() {
            return self.notify("Aucun diagnostic");
        }
        found.sort_by(|a, b| (a.3, &a.0, a.1).cmp(&(b.3, &b.0, b.1)));
        found.truncate(MAX_PLACES);
        let icons = self.config.ui.icons;
        let items = found
            .into_iter()
            .map(|(path, position, encoding, severity, message)| {
                let sign = crate::icons::severity(severity, icons);
                let label = format!("{sign} {}:{}", self.short_path(&path), position.line + 1);
                let detail = message.lines().next().unwrap_or("").to_string();
                Item::new(label, detail, Target::Place { path, position, encoding })
            })
            .collect();
        self.open_list(items);
    }

    pub(super) fn jump_problem(&mut self, forward: bool) {
        let starts: Vec<usize> = self.diagnostics().iter().map(|p| p.range.start).collect();
        let here = self.doc().cursor();
        let found = match forward {
            true => starts.iter().find(|&&s| s > here).or(starts.first()),
            false => starts.iter().rfind(|&&s| s < here).or(starts.last()),
        };
        match found {
            Some(&pos) => {
                self.doc_mut().set_cursor(pos, false);
                self.view.follow = true;
            }
            None => self.notify("Aucun diagnostic"),
        }
    }
}
