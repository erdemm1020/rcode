//! Replacing what the project search found. The files change in the editor and
//! are not written: each can be reviewed, undone or saved.
use super::{App, PaletteMode, Target};
use crate::project::{MAX_HITS, preview};
use crate::text::Document;
use crate::text::search::Matcher;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

/// The lines chosen in one file: number and what was shown of it.
type Chosen = BTreeMap<PathBuf, Vec<(usize, String)>>;

impl App {
    /// The project search with its replacement field.
    pub(super) fn open_project_replace(&mut self) {
        self.open_project_search();
        if let Some(palette) = self.palette.as_mut() {
            palette.in_replace = !palette.query.text.is_empty();
            palette.replace = Some(Default::default());
        }
    }

    pub(super) fn replace_in_project(&mut self) {
        let Some(palette) = self.palette.as_ref() else { return };
        let PaletteMode::Text { case_sensitive } = palette.mode else { return };
        let Some(with) = palette.replace.as_ref().map(|f| f.text.clone()) else { return };
        let query = palette.query.text.clone();
        if palette.waiting.is_some() {
            return self.notify("Recherche en cours : attendez la fin");
        }
        if palette.items.len() >= MAX_HITS {
            return self.notify("Trop de résultats pour tout voir : précisez la recherche");
        }
        let mut chosen = Chosen::new();
        for item in palette.matches.iter().filter_map(|&i| palette.items.get(i)) {
            if let Target::Place { path, position, .. } = &item.target {
                let line = (position.line, item.detail.clone());
                chosen.entry(path.clone()).or_default().push(line);
            }
        }
        if query.is_empty() || chosen.is_empty() {
            return self.notify("Rien à remplacer");
        }
        self.apply_replacement(chosen, &query, &with, case_sensitive);
    }

    fn apply_replacement(&mut self, chosen: Chosen, query: &str, with: &str, case: bool) {
        let matcher = Matcher::new(query, case);
        let length = query.chars().count();
        // Everything is prepared before anything changes.
        let (mut plan, mut skipped) = (Vec::new(), 0);
        for (path, lines) in chosen {
            let open = self.workspace.find(&path);
            let loaded = match open {
                Some(_) => None,
                None => match Document::open(&path) {
                    Ok(doc) if path.is_file() => Some(doc),
                    _ => {
                        let name = self.short_path(&path);
                        return self.notify(&format!("Remplacement abandonné : {name} illisible"));
                    }
                },
            };
            let rope = match (&loaded, open) {
                (Some(doc), _) => doc.rope(),
                (None, Some(id)) => self.workspace.document(id).rope(),
                (None, None) => continue,
            };
            let mut edits: Vec<(Range<usize>, String)> = Vec::new();
            for (number, shown) in lines {
                let text = (number < rope.len_lines()).then(|| rope.line(number).to_string());
                let text = text.as_deref().map(|t| t.trim_end_matches(['\r', '\n']));
                // Only a line still as it was shown.
                let Some(text) = text.filter(|t| preview(t) == shown) else {
                    skipped += 1;
                    continue;
                };
                let start = rope.line_to_char(number);
                edits.extend(
                    matcher
                        .matches(text.chars())
                        .map(|at| (start + at..start + at + length, with.to_string())),
                );
            }
            if !edits.is_empty() {
                plan.push((open, loaded, edits));
            }
        }
        let (files, count) = (plan.len(), plan.iter().map(|p| p.2.len()).sum::<usize>());
        for (open, loaded, edits) in plan {
            if let Some(id) = open {
                self.workspace.document_mut(id).apply_edits(edits, None);
            } else if let Some(mut doc) = loaded {
                doc.apply_edits(edits, None);
                self.workspace.add_background(doc);
            }
        }
        self.palette = None;
        self.searcher.cancel();
        self.view.follow = true;
        self.notify(&format!(
            "{count} remplacement(s) dans {files} fichier(s), à enregistrer (F1 : Tout enregistrer)"
        ));
        if skipped > 0 {
            self.notify(&format!("{skipped} ligne(s) changée(s) entre-temps laissée(s)"));
        }
    }
}
