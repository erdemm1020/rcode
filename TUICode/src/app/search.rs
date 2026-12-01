//! The file finder and the search in the project, shown in the palette.
use super::{App, Item, PaletteMode, Target};
use crate::lsp::position::{Encoding, Position};
use crate::project::{MAX_HITS, Reply, Request, Results};
use crate::workspace::identity;
use ropey::Rope;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

impl App {
    /// The folder being worked in.
    pub(super) fn project_root(&self) -> PathBuf {
        match &self.tree {
            Some(tree) => tree.root().to_path_buf(),
            None => identity(Path::new(".")),
        }
    }

    /// True while results are expected.
    pub fn searching(&self) -> bool {
        self.palette.as_ref().is_some_and(|p| p.waiting.is_some())
    }

    pub(super) fn open_finder(&mut self) {
        if !self.searcher.available() {
            return self.notify("Recherche indisponible");
        }
        self.open_list(Vec::new());
        if let Some(palette) = self.palette.as_mut() {
            palette.mode = PaletteMode::Files;
        }
        self.search_files(true);
    }

    pub(super) fn open_project_search(&mut self) {
        if !self.searcher.available() {
            return self.notify("Recherche indisponible");
        }
        let selected = self.doc().selected_text().filter(|t| !t.contains('\n'));
        let case_sensitive = self.last_search.as_ref().is_some_and(|s| s.1);
        self.open_list(Vec::new());
        if let Some(palette) = self.palette.as_mut() {
            palette.mode = PaletteMode::Text { case_sensitive };
            palette.query = super::Field::new(selected.unwrap_or_default());
        }
        self.search_text();
    }

    fn search_files(&mut self, refresh: bool) {
        let root = self.project_root();
        let Some(palette) = self.palette.as_mut() else { return };
        let request = Request::Files { root, query: palette.query.text.clone(), refresh };
        palette.waiting = self.searcher.send(request);
        palette.note = "…".into();
    }

    pub(super) fn search_text(&mut self) {
        let root = self.project_root();
        // Unsaved text replaces what the disk says.
        let open: HashMap<PathBuf, Rope> = self
            .workspace
            .documents_mut()
            .filter(|(_, d)| d.is_modified())
            .filter_map(|(_, d)| Some((identity(d.path()?), d.rope().clone())))
            .collect();
        let Some(palette) = self.palette.as_mut() else { return };
        let PaletteMode::Text { case_sensitive } = palette.mode else { return };
        palette.items.clear();
        palette.matches.clear();
        palette.selected = 0;
        let query = palette.query.text.clone();
        if query.is_empty() {
            self.searcher.cancel();
            palette.waiting = None;
            palette.note.clear();
            return;
        }
        let request = Request::Text { root, query, case_sensitive, open };
        palette.waiting = self.searcher.send(request);
        palette.note = "…".into();
    }

    /// The query of the finder changed: files, or commands after a `>`.
    pub(super) fn finder_changed(&mut self) {
        let Some(palette) = self.palette.as_mut() else { return };
        let Some(command) = palette.query.text.strip_prefix('>').map(str::to_string) else {
            // Coming back from the commands, their rows are of no use.
            if palette.items.first().is_some_and(|i| matches!(i.target, Target::Command(_))) {
                palette.items.clear();
                palette.matches.clear();
                palette.selected = 0;
            }
            return self.search_files(false);
        };
        self.searcher.cancel();
        let items = self.command_items();
        let Some(palette) = self.palette.as_mut() else { return };
        palette.items = items;
        palette.waiting = None;
        palette.note.clear();
        palette.rank(&command);
    }

    pub(super) fn search_reply(&mut self, reply: Reply) {
        let root = self.project_root();
        let Some(palette) = self.palette.as_mut().filter(|p| p.waiting == Some(reply.ticket))
        else {
            return;
        };
        match reply.results {
            Results::Files(files) => {
                palette.items = files
                    .into_iter()
                    .map(|f| {
                        let label = f.display().to_string();
                        Item::new(label, String::new(), Target::File(root.join(f)))
                    })
                    .collect();
                palette.matches = (0..palette.items.len()).collect();
                (palette.selected, palette.top) = (0, 0);
                palette.waiting = None;
                palette.note.clear();
            }
            Results::Text { hits, end } => {
                for hit in hits {
                    let shown = hit.path.strip_prefix(&root).unwrap_or(&hit.path);
                    let label = format!("{}:{}", shown.display(), hit.line + 1);
                    let position = Position { line: hit.line, character: hit.byte };
                    let target =
                        Target::Place { path: hit.path, position, encoding: Encoding::Utf8 };
                    palette.matches.push(palette.items.len());
                    palette.items.push(Item::new(label, hit.preview, target));
                }
                if let Some(cut) = end {
                    palette.waiting = None;
                    palette.note = match palette.items.len() {
                        0 => "aucun résultat".into(),
                        _ if cut => format!("{MAX_HITS} premiers résultats"),
                        n => format!("{n} résultat(s)"),
                    };
                }
            }
        }
        self.view.follow_list = true;
        self.reveal_lists();
    }
}
