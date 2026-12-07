//! The context menu: what can be done with the thing under the pointer.
use super::{App, Focus};
use crate::action::Action;
use crate::text::Motion;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

pub struct Entry {
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
    action: Action,
}

pub struct Menu {
    /// `None` is a separator.
    pub rows: Vec<Option<Entry>>,
    pub selected: usize,
    /// First visible row, when the screen is too small for all of them.
    pub top: usize,
    /// Where it was asked for.
    pub at: (u16, u16),
}

impl Menu {
    /// The label of the selected entry.
    pub fn label(&self) -> Option<&str> {
        self.rows.get(self.selected)?.as_ref().map(|e| e.label.as_str())
    }

    fn enabled(&self, row: usize) -> bool {
        self.rows.get(row).and_then(Option::as_ref).is_some_and(|e| e.enabled)
    }

    /// Selects the next usable entry going `forward` from `from`, going round.
    fn step(&mut self, from: usize, forward: bool) {
        let count = self.rows.len();
        let by = if forward { 1 } else { count - 1 };
        let next = (1..=count).map(|i| (from + i * by) % count).find(|&r| self.enabled(r));
        self.selected = next.unwrap_or(self.selected);
    }
}

/// A label, an action, and whether it can be used now; `None` is a separator.
type Wanted = Option<(&'static str, Action, bool)>;

impl App {
    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    /// Called by the UI once it has placed the menu.
    pub fn set_menu_area(&mut self, area: Rect) {
        self.view.screen.menu = area;
        let height = usize::from(area.height.saturating_sub(2));
        if let Some(menu) = self.menu.as_mut()
            && height > 0
        {
            menu.top = menu.top.clamp((menu.selected + 1).saturating_sub(height), menu.selected);
        }
    }

    fn open_menu(&mut self, at: (u16, u16), wanted: Vec<Wanted>) {
        self.close_completion();
        self.dismiss_suggestion();
        (self.prompt, self.link) = (None, None);
        let terminal = self.focus == Focus::Terminal;
        let rows = wanted
            .into_iter()
            .map(|row| {
                row.map(|(label, action, enabled)| {
                    let shortcut = match terminal {
                        true => self.keymap.terminal_shortcut(&action),
                        false => self.keymap.shortcut(&action),
                    };
                    let (label, shortcut) = (label.to_string(), shortcut.unwrap_or_default());
                    Entry { label, shortcut, enabled, action }
                })
            })
            .collect();
        let mut menu = Menu { rows, selected: 0, top: 0, at };
        menu.step(menu.rows.len().saturating_sub(1), true);
        self.menu = Some(menu);
    }

    /// A list of choices beside the cursor.
    pub(super) fn list_menu(&mut self, choices: Vec<(String, Action)>) {
        self.focus = Focus::Editor;
        let at = self.beside_cursor();
        self.open_menu(at, Vec::new());
        let rows = choices.into_iter().map(|(label, action)| {
            Some(Entry { label, shortcut: String::new(), enabled: true, action })
        });
        if let Some(menu) = self.menu.as_mut() {
            (menu.rows, menu.selected) = (rows.collect(), 0);
        }
    }

    /// The cell under the cursor of the focused pane.
    fn beside_cursor(&self) -> (u16, u16) {
        self.pane_area(self.workspace.active_pane()).map_or((0, 0), |area| {
            let corner = (area.text.x + area.gutter, area.text.y);
            let (x, y) = self.cell_of(area, self.doc().cursor()).unwrap_or(corner);
            (x, y + 1)
        })
    }

    /// For the text of the focused pane.
    pub(super) fn editor_menu(&mut self, at: (u16, u16)) {
        use Action::*;
        self.focus = Focus::Editor;
        self.sync_documents();
        let server = self.code.manager.check(self.view().doc).is_ok();
        let doc = self.doc();
        let (text, writable) = (!doc.is_image(), !doc.is_read_only());
        let named = text && doc.path().is_some();
        self.open_menu(
            at,
            vec![
                Some(("Aller à la définition", GotoDefinition, named)),
                Some(("Trouver les références", FindReferences, server)),
                Some(("Renommer le symbole", RenameSymbol, server && writable)),
                Some(("Informations", ShowInfo, server)),
                Some(("Correction rapide…", QuickFix, server && writable)),
                Some(("Formater le document", FormatDocument, server && writable)),
                None,
                Some(("Annuler", Undo, writable)),
                Some(("Rétablir", Redo, writable)),
                None,
                Some(("Couper", Cut, writable)),
                Some(("Copier", Copy, text)),
                Some(("Coller", Paste, writable)),
                Some(("Tout sélectionner", SelectAll, text)),
                None,
                Some(("Chercher…", Find, text)),
                Some(("Enregistrer", Save, writable)),
                Some(("Envoyer à Claude Code", SendToClaude, text)),
                Some(("Git…", GitPanel, self.git_status().is_some())),
                Some(("Réglages…", Settings, true)),
                Some(("Thèmes…", ThemeMarket, true)),
                Some(("Commandes…", Palette, true)),
            ],
        );
    }

    /// For the active tab of the focused pane.
    pub(super) fn tab_menu(&mut self, at: (u16, u16)) {
        use Action::*;
        self.focus = Focus::Editor;
        let preview = self.workspace.is_preview(self.view());
        let others = self.tab_count() > 1;
        let named = self.doc().path().is_some();
        self.open_menu(
            at,
            vec![
                Some(("Garder ouvert", KeepTab, preview)),
                Some(("Fermer", Close, true)),
                Some(("Fermer les autres", CloseOthers, others)),
                None,
                Some(("Diviser à droite", SplitRight, true)),
                Some(("Diviser en bas", SplitDown, true)),
                None,
                Some(("Copier le chemin", CopyPath, named)),
                Some(("Copier le chemin relatif", CopyRelativePath, named)),
                Some(("Montrer dans l'explorateur", RevealInTree, named)),
            ],
        );
    }

    /// For the selected entry of the explorer.
    pub(super) fn tree_menu(&mut self, at: (u16, u16)) {
        use Action::*;
        let Some(tree) = self.tree.as_ref() else { return };
        self.focus = Focus::Explorer;
        let root = tree.selected_index() == 0;
        let folder = tree.selected().path.is_dir();
        let mut wanted = match folder {
            true => vec![Some(("Déplier ou replier", Confirm, !root))],
            false => {
                vec![Some(("Ouvrir", Confirm, true)), Some(("Ouvrir à droite", OpenAside, true))]
            }
        };
        wanted.extend([
            None,
            Some(("Nouveau fichier", NewFile, true)),
            Some(("Nouveau dossier", NewFolder, true)),
            Some(("Renommer", Rename, !root)),
            Some(("Supprimer", DeleteEntry, !root)),
            None,
            Some(("Copier le chemin", CopyPath, true)),
            Some(("Copier le chemin relatif", CopyRelativePath, !root)),
            None,
            Some(("Actualiser", Refresh, true)),
            Some(("Fichiers cachés", ToggleHidden, true)),
        ]);
        self.open_menu(at, wanted);
    }

    /// For the terminal panel.
    pub(super) fn terminal_menu(&mut self, at: (u16, u16)) {
        use Action::*;
        self.focus = Focus::Terminal;
        self.open_menu(
            at,
            vec![
                Some(("Copier", Copy, true)),
                Some(("Coller", Paste, true)),
                None,
                Some(("Nouveau terminal", NewTerminal, true)),
                Some(("Fermer le terminal", CloseTerminal, true)),
                None,
                Some(("Revenir à l'éditeur", FocusEditor, true)),
            ],
        );
    }

    /// Opened from the keyboard: beside the cursor or the selected entry.
    pub(super) fn keyboard_menu(&mut self) {
        let screen = self.screen();
        if self.focus == Focus::Explorer
            && let Some(tree) = self.tree.as_ref()
        {
            let row = tree.selected_index().saturating_sub(tree.top) as u16;
            let at = (screen.explorer.x + 4, screen.explorer.y + row + 1);
            return self.tree_menu(at);
        }
        if self.focus == Focus::Terminal {
            return self.terminal_menu((screen.terminal.x, screen.terminal.y));
        }
        let at = self.beside_cursor();
        self.editor_menu(at);
    }

    /// Keys and clicks while the menu is open.
    pub(super) fn menu_action(&mut self, action: Action) {
        use Action::*;
        let Some(menu) = self.menu.as_mut() else { return };
        let (last, selected) = (menu.rows.len() - 1, menu.selected);
        match action {
            Move(Motion::Up) => menu.step(menu.selected, false),
            Move(Motion::Down) => menu.step(menu.selected, true),
            Move(Motion::Home | Motion::PageUp) => menu.step(last, true),
            Move(Motion::End | Motion::PageDown) => menu.step(0, false),
            Confirm | Newline => self.activate_entry(selected),
            MenuClick(row) => self.activate_entry(row),
            Cancel | ContextMenu => self.menu = None,
            // Typing must not reach the text behind.
            InsertChar(_) | InsertText(_) | Backspace | Delete | Move(_) => {}
            other => {
                self.menu = None;
                self.route(other);
            }
        }
    }

    fn activate_entry(&mut self, row: usize) {
        if !self.menu.as_ref().is_some_and(|m| m.enabled(row)) {
            return;
        }
        let entry = self.menu.take().and_then(|mut m| m.rows.swap_remove(row));
        if let Some(entry) = entry {
            self.run(entry.action);
        }
    }

    /// The row of the menu under the pointer.
    fn menu_row(&self, event: &MouseEvent) -> Option<usize> {
        let area = self.screen().menu;
        let inner = Rect {
            x: area.x + 1,
            y: area.y + 1,
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(2),
        };
        inner
            .contains((event.column, event.row).into())
            .then(|| self.menu.as_ref().map_or(0, |m| m.top) + usize::from(event.row - inner.y))
    }

    /// `Err` gives the event back: it is for what lies behind the closed menu.
    pub(super) fn menu_mouse(&mut self, event: MouseEvent) -> Result<Option<Action>, ()> {
        use MouseEventKind as K;
        let row = self.menu_row(&event);
        let inside = self.screen().menu.contains((event.column, event.row).into());
        Ok(match event.kind {
            K::Moved => {
                if let Some(menu) = self.menu.as_mut()
                    && let Some(row) = row.filter(|&r| menu.enabled(r))
                {
                    menu.selected = row;
                }
                None
            }
            K::Down(button) if !inside => {
                if button == MouseButton::Right {
                    self.menu = None;
                    return Err(());
                }
                Some(Action::Cancel)
            }
            K::Down(_) => row.map(Action::MenuClick),
            K::ScrollUp => Some(Action::Move(Motion::Up)),
            K::ScrollDown => Some(Action::Move(Motion::Down)),
            _ => None,
        })
    }
}
