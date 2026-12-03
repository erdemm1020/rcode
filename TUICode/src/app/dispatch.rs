//! Sends every action to the part of the editor that handles it.
use super::{App, Focus, PromptKind};
use crate::action::Action;
use crate::workspace::Axis;

impl App {
    /// Sends an action to whatever has the focus.
    pub fn dispatch(&mut self, action: Action) {
        let before = self.view().doc;
        self.route(action);
        self.leave_document(before);
    }

    pub(super) fn route(&mut self, action: Action) {
        if self.menu.is_some() {
            self.menu_action(action);
        } else if self.git_panel.is_some() {
            self.git_panel_action(action);
        } else if self.market().is_some() {
            self.market_action(action);
        } else if self.settings.is_some() {
            self.settings_action(action);
        } else if self.palette.is_some() {
            self.palette_action(action);
        } else if self.prompt.is_some() {
            self.prompt_action(action);
        } else if self.popup.is_some() {
            self.completion_action(action);
        } else {
            self.run(action);
        }
    }

    /// Executes an action, ignoring any open input.
    pub(super) fn run(&mut self, action: Action) {
        use Action::*;
        // Anything but typing or scrolling leaves the completion behind.
        if !matches!(action, InsertChar(_) | Backspace | Scroll { .. }) {
            self.close_completion();
        }
        if action == Cancel {
            self.dismiss_suggestion();
        }
        match action {
            Suggest => self.suggest_now(),
            AcceptSuggestion => {
                if !self.accept_suggestion() {
                    self.notify("Aucune suggestion");
                }
            }
            Indent if self.suggestion().is_some() => _ = self.accept_suggestion(),
            Palette => self.open_palette(),
            SaveAll => self.save_all(),
            ShowInfo => self.show_info(),
            FormatDocument => self.format_document(),
            QuickFix => self.quick_fix(),
            ApplyFix(index) => self.apply_fix(index),
            Complete | GotoDefinition | FindReferences | RenameSymbol | GoBack | NextDiagnostic
            | PrevDiagnostic | Diagnostics | RestartServers => {
                self.code_action(action);
            }
            Save => self.save(),
            SaveAs if self.doc().is_image() => self.notify("Une image ne s'enregistre pas"),
            SaveAs => self.ask(PromptKind::SaveAs),
            Open => self.ask(PromptKind::Open),
            Quit => self.request_quit(),
            Find | Replace | FindNext | FindPrev => {
                self.focus = Focus::Editor;
                self.view.follow = true;
                match action {
                    Find => self.open_find(false),
                    Replace => self.open_find(true),
                    _ => self.search_step(action == FindNext),
                }
            }
            New => {
                self.workspace.open_new();
                self.focus_editor();
            }
            Close => self.close(),
            CloseTab(index) => {
                self.workspace.activate_tab(index);
                self.focus_editor();
                self.close();
            }
            ActivateTab(index) => {
                self.workspace.activate_tab(index);
                self.focus_editor();
            }
            NextFile | PrevFile => {
                self.workspace.cycle_tab(if action == NextFile { 1 } else { -1 });
                self.focus_editor();
            }
            SplitRight => self.split(Axis::Row),
            SplitDown => self.split(Axis::Column),
            FocusPane(pane) => {
                self.workspace.focus_pane(pane);
                self.focus_editor();
            }
            NextPane | PrevPane => {
                self.workspace.cycle_pane(if action == NextPane { 1 } else { -1 });
                self.focus_editor();
            }
            ClosePane => self.close_pane(),
            Scroll { pane, lines, cols } => {
                let room = self.pane_area(pane).and_then(|a| self.room(a));
                self.workspace.scroll(pane, lines, cols, room);
            }
            ToggleWrap => self.toggle_wrap(),
            ToggleExplorer => self.toggle_explorer(),
            FocusExplorer => self.toggle_explorer_focus(),
            Refresh => self.refresh_tree(),
            ToggleHidden => self.toggle_hidden(),
            NewFile | NewFolder => self.ask_new_entry(action == NewFolder),
            Rename => self.ask_rename(),
            DeleteEntry => self.ask_delete(),
            ExplorerClick(row) => self.click_tree(row),
            ExplorerKeep(row) => self.keep_from_tree(row),
            KeepTab => self.workspace.keep_tab(),
            MoveTabLeft | MoveTabRight => self.shift_tab(action == MoveTabRight),
            MoveTab { pane, index } => {
                self.workspace.move_tab(pane, index);
                self.focus_editor();
            }
            ContextMenu => self.keyboard_menu(),
            CloseOthers => self.close_others(),
            CopyPath | CopyRelativePath => self.copy_path(action == CopyRelativePath),
            RevealInTree => self.reveal_in_explorer(),
            OpenAside => self.open_aside(),
            ExplorerScroll(lines) => self.scroll_tree(lines),
            ToggleTerminal => self.toggle_terminal(),
            ClaudeCode => self.claude_code(),
            SendToClaude => self.send_to_claude(),
            NewTerminal => self.new_terminal(),
            CloseTerminal => self.close_terminal(),
            NextTerminal | PrevTerminal => {
                self.terminals.cycle(if action == NextTerminal { 1 } else { -1 });
                self.focus_terminal();
            }
            ActivateTerminal(index) => {
                self.terminals.activate(index);
                self.focus_terminal();
            }
            CloseTerminalTab(index) => {
                self.terminals.activate(index);
                self.close_terminal();
            }
            TerminalMouse(event) => self.terminal_mouse(event),
            FocusEditor => self.focus_editor(),
            VimKey(key) => self.vim_key(key),
            Settings => self.open_settings(),
            ThemeMarket => self.open_market(),
            GitPanel => self.open_git_panel(),
            OpenConfig => self.open_config(),
            ToggleVim => self.toggle_vim(),
            VimMouseDone => self.vim_after_mouse(),
            Wider | Narrower | Taller | Shorter => self.resize_focused(action),
            ResizeTo { column, row } => self.resize_drag(column, row),
            FindFile => self.open_finder(),
            GitDiffFile | GitDiffProject | NextChange | PrevChange => {
                self.focus_editor();
                self.git_action(action);
            }
            SearchProject => self.open_project_search(),
            ReplaceInProject => self.open_project_replace(),
            _ if self.focus == Focus::Explorer => self.tree_action(action),
            _ if self.focus == Focus::Terminal => self.terminal_action(action),
            _ => self.edit(action),
        }
    }

    pub(super) fn focus_editor(&mut self) {
        self.focus = Focus::Editor;
        self.view.follow = true;
    }

    pub(super) fn split(&mut self, axis: Axis) {
        if self.has_room_to_split(axis) {
            self.workspace.split(axis);
            self.focus_editor();
        } else {
            self.notify("Pas assez de place pour diviser");
        }
    }
}
