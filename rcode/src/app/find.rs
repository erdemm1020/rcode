//! Search and replace.
use super::{App, Field, Prompt, PromptKind};
use crate::text::search::{self, Matcher};
use std::ops::Range;

impl App {
    pub(super) fn open_find(&mut self, replace: bool) {
        let doc = self.doc();
        let mut prompt = Prompt::new(match replace {
            true => PromptKind::Replace,
            false => PromptKind::Find,
        });
        prompt.origin = doc.selection().map_or(doc.cursor(), |r| r.start);
        prompt.case_sensitive = self.last_search.as_ref().is_some_and(|s| s.1);
        if let Some(text) = doc.selected_text().filter(|t| !t.contains('\n')) {
            prompt.fields[0] = Field::new(text);
        }
        self.prompt = Some(prompt);
        self.incremental_search();
    }

    /// The query being typed, else the last one used.
    fn query(&self) -> Option<(String, bool)> {
        match self.prompt.as_ref().filter(|p| p.is_search()) {
            Some(p) => Some((p.fields[0].text.clone(), p.case_sensitive)),
            None => self.last_search.clone(),
        }
        .filter(|(q, _)| !q.is_empty())
    }

    fn select_match(&mut self, found: Option<Range<usize>>) {
        match found {
            Some(range) => {
                let doc = self.doc_mut();
                doc.set_cursor(range.start, false);
                doc.set_cursor(range.end, true);
            }
            None => self.notify("Aucun résultat"),
        }
        self.view.follow = true;
    }

    /// Searches again from where the prompt was opened.
    pub(super) fn incremental_search(&mut self) {
        if let Some(p) = &self.prompt
            && let PromptKind::VimSearch { forward, origin } = p.kind
        {
            let query = p.fields[0].text.clone();
            return self.vim_incremental(&query, forward, origin);
        }
        let Some(p) = self.prompt.as_ref().filter(|p| p.is_search() && p.active == 0) else {
            return;
        };
        let origin = p.origin;
        self.status.clear();
        let Some((query, case)) = self.query() else {
            return self.doc_mut().set_cursor(origin, false);
        };
        let found = search::find_next(self.doc().rope(), &query, origin, case);
        if found.is_none() {
            self.doc_mut().set_cursor(origin, false);
        }
        self.last_search = Some((query, case));
        self.select_match(found);
    }

    pub(super) fn search_step(&mut self, forward: bool) {
        let Some((query, case)) = self.query() else {
            if self.prompt.is_none() {
                self.open_find(false);
            }
            return;
        };
        let doc = self.doc();
        let here = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
        let found = match forward {
            true => search::find_next(doc.rope(), &query, here.end, case),
            false => search::find_prev(doc.rope(), &query, here.start, case),
        };
        self.last_search = Some((query, case));
        self.select_match(found);
    }

    /// Replaces the selected match (if it is one) and moves to the next.
    pub(super) fn replace_one(&mut self) {
        let Some((query, case)) = self.query() else { return };
        let Some(with) = self.prompt.as_ref().and_then(|p| p.fields.get(1)) else { return };
        let with = with.text.clone();
        if let (Some(range), Some(text)) = (self.doc().selection(), self.doc().selected_text()) {
            let is_match = text.chars().count() == query.chars().count()
                && Matcher::new(&query, case).matches(text.chars()).next() == Some(0);
            if is_match {
                self.doc_mut().replace_range(range, &with);
            }
        }
        self.search_step(true);
    }

    pub(super) fn replace_all(&mut self) {
        let Some(p) = self.prompt.as_ref().filter(|p| matches!(p.kind, PromptKind::Replace)) else {
            return;
        };
        let (with, case) = (p.fields[1].text.clone(), p.case_sensitive);
        let Some((query, _)) = self.query() else { return };
        let count = self.doc_mut().replace_all(&query, &with, case);
        self.prompt = None;
        self.view.follow = true;
        self.notify(&format!("{count} remplacement(s)"));
    }
}
