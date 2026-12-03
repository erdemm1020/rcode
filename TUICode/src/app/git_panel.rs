//! The Git window: what changed, indexing and committing. Nothing is pushed.
use super::{App, Field};
use crate::action::Action;
use crate::git::{ChangeRow, Job};
use crate::text::Motion;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::path::PathBuf;

#[derive(Default)]
pub struct GitPanel {
    /// Top of the repository, once known.
    top: PathBuf,
    /// Indexed files first.
    pub rows: Vec<ChangeRow>,
    pub selected: usize,
    /// First visible line of the list, section titles included.
    pub scroll: usize,
    /// The commit message being typed.
    pub message: Option<Field>,
    /// An answer from git is awaited.
    pub busy: bool,
}

/// Where the window was drawn.
#[derive(Default, Clone)]
pub struct GitAreas {
    pub frame: Rect,
    pub close: Rect,
    pub list: Rect,
    /// Row of `GitPanel::rows` on each line of the list; `None` for titles.
    pub lines: Vec<Option<usize>>,
}

impl App {
    pub fn git_panel(&self) -> Option<&GitPanel> {
        self.git_panel.as_ref()
    }

    /// Called by the UI once it has placed the window.
    pub fn set_git_areas(&mut self, areas: GitAreas, scroll: usize) {
        self.view.screen.git = areas;
        if let Some(panel) = self.git_panel.as_mut() {
            panel.scroll = scroll;
        }
    }

    pub(super) fn open_git_panel(&mut self) {
        if !self.config.git.enabled || self.git_status().is_none() {
            return self.notify("Pas de dépôt Git ici");
        }
        self.close_completion();
        (self.palette, self.prompt, self.link, self.settings) = (None, None, None, None);
        self.git_panel = Some(GitPanel::default());
        let root = self.project_root();
        self.git_ask(Job::Changes(root));
    }

    fn git_ask(&mut self, job: Job) {
        let sent = self.git.send(job);
        if let Some(panel) = self.git_panel.as_mut() {
            panel.busy = sent;
        }
    }

    /// New lists from git.
    pub(super) fn changes_arrived(
        &mut self,
        found: Result<(PathBuf, Vec<ChangeRow>), String>,
        failed: Option<String>,
    ) {
        if let Some(reason) = failed {
            self.notify(&format!("Git : {reason}"));
        }
        let Some(panel) = self.git_panel.as_mut() else { return };
        panel.busy = false;
        match found {
            Ok((top, rows)) => {
                (panel.top, panel.rows) = (top, rows);
                panel.selected = panel.selected.min(panel.rows.len().saturating_sub(1));
            }
            Err(e) => {
                self.git_panel = None;
                self.notify(&format!("Git : {e}"));
            }
        }
    }

    pub(super) fn committed(&mut self, result: Result<String, String>) {
        match result {
            Ok(line) => {
                self.notify(&format!("Commit fait : {line}"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.message = None;
                }
            }
            Err(e) => self.notify(&format!("Commit impossible : {e}")),
        }
        // The lines are compared with the new commit.
        self.refresh_git();
        if self.git_panel.is_some() {
            let root = self.project_root();
            self.git_ask(Job::Changes(root));
        }
    }

    /// Indexes or unindexes some rows.
    fn stage(&mut self, rows: Vec<ChangeRow>, into: bool) {
        let Some(top) = self.git_panel.as_ref().map(|p| p.top.clone()) else { return };
        if rows.is_empty() {
            return self.notify(if into { "Rien à indexer" } else { "Rien d'indexé" });
        }
        self.git_ask(Job::Stage { top, rows, into });
    }

    fn toggle_row(&mut self, index: usize) {
        let row = self.git_panel.as_ref().and_then(|p| p.rows.get(index)).cloned();
        if let Some(row) = row {
            let into = !row.staged;
            self.stage(vec![row], into);
        }
    }

    fn stage_all(&mut self, into: bool) {
        let Some(panel) = &self.git_panel else { return };
        // Adding a conflicted file would declare it resolved: only by name.
        let conflict = |r: &ChangeRow| into && r.code == 'U';
        let conflicts = panel.rows.iter().any(conflict);
        let wanted = panel.rows.iter().filter(|r| r.staged != into && !conflict(r));
        let rows: Vec<ChangeRow> = wanted.cloned().collect();
        if !rows.is_empty() || !conflicts {
            self.stage(rows, into);
        }
        if conflicts {
            self.notify("Fichiers en conflit laissés : Espace une fois le conflit réglé");
        }
    }

    fn ask_message(&mut self) {
        let Some(panel) = self.git_panel.as_mut() else { return };
        if !panel.rows.iter().any(|r| r.staged) {
            return self.notify("Rien d'indexé : Espace indexe un fichier, a les indexe tous");
        }
        panel.message = Some(Field::default());
        if self.workspace.unsaved() > 0 {
            self.notify("Attention : des modifications ne sont pas enregistrées");
        }
    }

    fn send_commit(&mut self) {
        let Some(panel) = &self.git_panel else { return };
        let Some(message) = panel.message.as_ref().map(|f| f.text.trim().to_string()) else {
            return;
        };
        if message.is_empty() {
            return self.notify("Écrivez un message de commit");
        }
        let top = panel.top.clone();
        self.git_ask(Job::Commit { top, message });
    }

    fn show_row(&mut self, index: usize) {
        let Some(panel) = &self.git_panel else { return };
        let Some(row) = panel.rows.get(index).cloned() else { return };
        let top = panel.top.clone();
        self.git_panel = None;
        // A file new to git has no difference to show: open it.
        if row.code == '?' {
            self.open_path(&top.join(&row.path));
        } else if self.git.send(Job::RowDiff { top, row }) {
            self.git.expect_view();
        }
    }

    pub(super) fn git_panel_action(&mut self, action: Action) {
        use Action::*;
        let Some(panel) = self.git_panel.as_mut() else { return };
        let last = panel.rows.len().saturating_sub(1);
        let (selected, busy) = (panel.selected, panel.busy);
        let action = match action {
            Paste => InsertText(self.clipboard.get()),
            other => other,
        };
        // While the message is typed, letters are letters.
        if let Some(message) = panel.message.as_mut() {
            match action {
                Cancel => panel.message = None,
                Confirm | Newline if !busy => self.send_commit(),
                Quit => {
                    self.git_panel = None;
                    self.run(Quit);
                }
                other => _ = message.edit(&other),
            }
            return;
        }
        let action = match action {
            InsertChar(c) => match c {
                'q' => GitClose,
                'j' => Move(Motion::Down),
                'k' => Move(Motion::Up),
                ' ' => GitToggle(selected),
                'c' => return self.ask_message(),
                'a' if !busy => return self.stage_all(true),
                'u' if !busy => return self.stage_all(false),
                'r' => {
                    let root = self.project_root();
                    return self.git_ask(Job::Changes(root));
                }
                _ => return,
            },
            other => other,
        };
        match action {
            Move(Motion::Up) => panel.selected = if selected == 0 { last } else { selected - 1 },
            Move(Motion::Down) => panel.selected = if selected >= last { 0 } else { selected + 1 },
            Move(Motion::PageUp) => panel.selected = selected.saturating_sub(10),
            Move(Motion::PageDown) => panel.selected = (selected + 10).min(last),
            Move(Motion::Home | Motion::DocStart) => panel.selected = 0,
            Move(Motion::End | Motion::DocEnd) => panel.selected = last,
            GitRow(wanted) => panel.selected = wanted.min(last),
            // One command at a time: the lists must be up to date.
            GitToggle(index) if !busy => {
                panel.selected = index.min(last);
                self.toggle_row(index);
            }
            Confirm | Newline if !busy => self.show_row(selected),
            Cancel | GitClose | GitPanel => self.git_panel = None,
            Quit => {
                self.git_panel = None;
                self.run(Quit);
            }
            _ => {}
        }
    }

    pub(super) fn git_mouse(&mut self, event: MouseEvent) -> Option<Action> {
        use MouseEventKind as K;
        match event.kind {
            K::ScrollUp => return Some(Action::Move(Motion::Up)),
            K::ScrollDown => return Some(Action::Move(Motion::Down)),
            K::Down(MouseButton::Left) => {}
            _ => return None,
        }
        let areas = &self.screen().git;
        let at = (event.column, event.row).into();
        if areas.close.contains(at) || !areas.frame.contains(at) {
            return Some(Action::GitClose);
        }
        if !areas.list.contains(at) {
            return None;
        }
        let row = (*areas.lines.get(usize::from(event.row - areas.list.y))?)?;
        // The box at the start of the line indexes; the name selects, then shows.
        if event.column < areas.list.x + 6 {
            return Some(Action::GitToggle(row));
        }
        Some(match self.git_panel.as_ref()?.selected == row {
            true => Action::Confirm,
            false => Action::GitRow(row),
        })
    }
}
