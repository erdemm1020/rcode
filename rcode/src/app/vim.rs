//! Vim controls in the application.
use super::{App, Focus, PromptKind};
use crate::action::Action;
use crate::text::search::{self, Matcher};
use crate::vim::{Command, Effect, Mode, Vim, parse_command};
use crate::workspace::{Axis, DocId};
use ratatui::crossterm::event::KeyEvent;
use std::ops::Range;

/// The engine, and what the editor remembers for it.
#[derive(Default)]
pub(super) struct Controls {
    pub vim: Vim,
    /// Direction of the last search.
    forward: bool,
}

impl App {
    /// `None` with the classic controls.
    pub fn vim_mode(&self) -> Option<Mode> {
        self.vim.as_ref().map(|c| c.vim.mode())
    }

    /// The command being typed, such as `2d`.
    pub fn vim_pending(&self) -> &str {
        self.vim.as_ref().map_or("", |c| c.vim.pending())
    }

    /// True when the cursor sits on a character rather than between two.
    pub fn block_cursor(&self) -> bool {
        self.vim_mode().is_some_and(|m| m != Mode::Insert)
    }

    /// What is highlighted in the focused document.
    pub fn selection(&self) -> Option<Range<usize>> {
        let visual = self.vim.as_ref().and_then(|c| c.vim.selection(self.doc()));
        visual.or_else(|| self.doc().selection())
    }

    /// Switches the engine on or off according to the settings.
    pub(super) fn set_controls(&mut self) {
        let wanted = self.config.editor.controls == "vim";
        if wanted && self.vim.is_none() {
            self.vim = Some(Controls::default());
        } else if !wanted {
            self.vim = None;
        }
    }

    /// Called after an action: `before` is the document it started on.
    pub(super) fn leave_document(&mut self, before: DocId) {
        if before == self.view().doc {
            return;
        }
        let Some(controls) = self.vim.as_mut() else { return };
        let old = self.workspace.is_open(before).then(|| self.workspace.document_mut(before));
        controls.vim.leave(old);
    }

    /// Keeps the normal mode cursor on a character, whatever moved it.
    pub(super) fn settle_vim(&mut self) {
        let busy = self.prompt.is_some() || self.palette.is_some() || self.focus != Focus::Editor;
        if let Some(controls) = self.vim.as_mut().filter(|_| !busy) {
            controls.vim.settle(self.workspace.doc_mut());
        }
    }

    pub(super) fn vim_key(&mut self, key: KeyEvent) {
        let Some(controls) = self.vim.as_mut() else { return };
        self.view.follow = true;
        let doc = self.workspace.doc_mut();
        let effects = controls.vim.key(key, doc, &mut self.clipboard);
        for effect in effects {
            match effect {
                Effect::Run(action) => self.run(action),
                Effect::Replay(actions) => {
                    actions.into_iter().for_each(|a| self.edit(a));
                    self.close_completion();
                    if let Some(controls) = self.vim.as_mut() {
                        controls.vim.finish_replay(self.workspace.doc_mut());
                    }
                }
                Effect::CommandLine => self.ask(PromptKind::VimCommand),
                Effect::SearchPrompt { forward } => self.open_vim_search(forward),
                Effect::SearchNext { reverse } => self.vim_search_next(reverse),
                Effect::Searched { query, forward } => {
                    self.last_search = Some((query, true));
                    if let Some(controls) = self.vim.as_mut() {
                        controls.forward = forward;
                    }
                }
            }
        }
    }

    /// Leaves the insert mode, as Escape does.
    pub(super) fn vim_escape(&mut self) {
        if let Some(controls) = self.vim.as_mut() {
            controls.vim.escape(self.workspace.doc_mut());
        }
    }

    pub(super) fn vim_after_mouse(&mut self) {
        if let Some(controls) = self.vim.as_mut() {
            controls.vim.after_mouse(self.workspace.doc_mut());
        }
    }

    fn open_vim_search(&mut self, forward: bool) {
        let origin = self.doc().cursor();
        self.ask(PromptKind::VimSearch { forward, origin });
    }

    /// Moves the cursor to the match found while typing `/` or `?`.
    pub(super) fn vim_incremental(&mut self, query: &str, forward: bool, origin: usize) {
        let rope = self.doc().rope();
        let found = match forward {
            true => search::find_next(rope, query, origin + 1, false),
            false => search::find_prev(rope, query, origin, false),
        };
        let target = found.map_or(origin, |r| r.start);
        self.doc_mut().set_cursor(target, false);
        self.view.follow = true;
    }

    pub(super) fn vim_search_done(&mut self, query: String, forward: bool) {
        if query.is_empty() {
            return;
        }
        if search::find_next(self.doc().rope(), &query, 0, false).is_none() {
            self.notify("Aucun résultat");
        }
        self.last_search = Some((query, false));
        if let Some(controls) = self.vim.as_mut() {
            controls.forward = forward;
        }
    }

    fn vim_search_next(&mut self, reverse: bool) {
        let Some((query, case)) = self.last_search.clone() else {
            return self.notify("Aucune recherche précédente");
        };
        let forward = self.vim.as_ref().is_none_or(|c| c.forward) != reverse;
        let (rope, cursor) = (self.doc().rope(), self.doc().cursor());
        let found = match forward {
            true => search::find_next(rope, &query, cursor + 1, case),
            false => search::find_prev(rope, &query, cursor, case),
        };
        match found {
            Some(range) => self.doc_mut().set_cursor(range.start, false),
            None => self.notify("Aucun résultat"),
        }
    }

    pub(super) fn vim_command(&mut self, line: &str) {
        match parse_command(line) {
            Command::Write(None) => self.save(),
            Command::Write(Some(path)) => self.save_to(path),
            Command::WriteAll => self.save_all(),
            Command::WriteQuit => {
                // Quitting cannot wait for a formatting.
                match self.doc().path().is_some() && !self.doc().changed_on_disk() {
                    true if !self.doc().is_read_only() => self.write(None),
                    _ => self.save(),
                }
                if self.prompt.is_none() && !self.doc().is_modified() {
                    self.vim_quit(false);
                }
            }
            Command::Quit { force } => self.vim_quit(force),
            Command::QuitAll { force } => {
                if force {
                    self.quit_now();
                } else if self.workspace.unsaved() > 0 {
                    self.notify("Modifications non enregistrées (:qa! pour forcer)");
                } else {
                    self.run(Action::Quit);
                }
            }
            Command::Edit(path) => {
                self.open_path(&path);
            }
            Command::Goto(line) => {
                let line = line.clamp(1, self.doc().rope().len_lines());
                let first = self.doc().first_non_blank(line - 1);
                self.doc_mut().set_cursor(first, false);
                self.view.follow = true;
            }
            Command::Substitute { whole, from, to, global, ignore_case } => {
                self.substitute(whole, &from, &to, global, !ignore_case);
            }
            Command::Split { stacked } => {
                self.split(if stacked { Axis::Column } else { Axis::Row });
            }
            Command::NextTab => self.run(Action::NextFile),
            Command::PrevTab => self.run(Action::PrevFile),
            Command::ClearSearch => {}
            Command::Unknown(text) => self.notify(&format!("Commande inconnue : {text}")),
        }
    }

    /// `:q` closes the tab; the last one closes the editor.
    fn vim_quit(&mut self, force: bool) {
        let last = self.workspace.pane_ids().len() == 1 && self.tab_count() == 1;
        let losing = self.workspace.closing_loses_changes();
        if losing && !force {
            return self.notify("Modifications non enregistrées (:q! pour forcer)");
        }
        if !last {
            self.workspace.close_tab();
            self.view.follow = true;
        } else if force {
            self.quit_now();
        } else {
            self.run(Action::Quit);
        }
    }

    /// `:s`, on the current line or the whole file, as one undo step.
    fn substitute(&mut self, whole: bool, from: &str, to: &str, global: bool, case: bool) {
        let doc = self.doc();
        let current = doc.line_of(doc.cursor());
        let lines = match whole {
            true => 0..doc.rope().len_lines(),
            false => current..current + 1,
        };
        let matcher = Matcher::new(from, case);
        let length = from.chars().count();
        let mut edits = Vec::new();
        for line in lines {
            let (start, end) = (doc.line_start(line), doc.line_end(line));
            let found = matcher.matches(doc.rope().slice(start..end).chars());
            let wanted = if global { usize::MAX } else { 1 };
            edits.extend(
                found.take(wanted).map(|at| (start + at..start + at + length, to.to_string())),
            );
        }
        let count = edits.len();
        if count == 0 {
            return self.notify(&format!("Motif introuvable : {from}"));
        }
        self.doc_mut().apply_edits(edits, None);
        self.view.follow = true;
        self.notify(&format!("{count} remplacement(s)"));
    }
}
