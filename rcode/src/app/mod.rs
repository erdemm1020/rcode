//! Application state. Every input becomes an `Action`, executed here.
mod autosave;
mod claude;
mod code;
mod completion;
mod dispatch;
mod editor;
mod entries;
mod files;
mod filetree;
mod find;
mod fixes;
mod format;
mod git;
mod git_panel;
mod info;
mod link;
mod lookup;
mod market;
mod menu;
mod mouse;
mod mouse_tabs;
mod mouse_terminal;
mod navigate;
mod palette;
mod pictures;
mod prompt;
mod rename;
mod replace;
mod resize;
mod search;
mod session;
mod settings;
mod settings_window;
mod suggest;
mod syntax;
mod terminal;
pub mod tui;
mod view;
mod vim;
mod watch;
mod wrap;

pub use code::Problem;
pub use completion::Completion;
pub use git_panel::{GitAreas, GitPanel};
pub use info::{Info, InfoKind, InfoLine, Subject};
pub use market::{MarketAreas, MarketWindow, ThemeRow, ThemeState};
pub use menu::{Entry, Menu};
pub use palette::{Item, Mode as PaletteMode, Palette, Target};
pub use pictures::Picture;
pub use prompt::{Field, Pending, Prompt, PromptKind};
pub use session::last_folder;
pub use settings_window::{Control, SettingRow, SettingsAreas, SettingsWindow, first_category};
pub use syntax::Message;
pub use view::{PaneArea, Screen, TabHit};
pub use wrap::TextRow;

use crate::action::Action;
use crate::clipboard::Clipboard;
use crate::config::Config;
use crate::keymap::{Context, Keymap};
use crate::lsp::Connector;
use crate::project::Searcher;
use crate::syntax::{Highlighter, Registry};
use crate::terminal::Panel;
use crate::text::{Document, Stamp};
use crate::theme::Theme;
use crate::vim::Mode;
use crate::workspace::explorer::Explorer;
use crate::workspace::{DocId, View, Workspace};
use ratatui::crossterm::event::{Event, KeyEvent, KeyEventKind};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Editor,
    Explorer,
    Terminal,
}

pub struct App {
    config: Config,
    keymap: Keymap,
    workspace: Workspace,
    /// Kept while hidden, so that folders stay open.
    tree: Option<Explorer>,
    tree_visible: bool,
    /// Which part receives the keys.
    focus: Focus,
    terminals: Panel,
    /// Text to paste into Claude Code once it is ready.
    for_claude_later: Option<String>,
    /// Columns of the panel on the right, once chosen.
    side_width: Option<u16>,
    explorer_width: u16,
    terminal_height: u16,
    /// Disk versions already reported to the user, per document.
    warned: HashMap<DocId, Option<Stamp>>,
    /// Suggestions written by a model.
    ai: suggest::Ai,
    /// How long each document has been left alone, for automatic saving.
    idle: HashMap<DocId, autosave::Idle>,
    searcher: Searcher,
    git: git::Git,
    pictures: pictures::Pictures,
    /// Where `config.toml`, themes and languages are.
    folder: Option<PathBuf>,
    /// The Vim engine, with the Vim controls.
    vim: Option<vim::Controls>,
    /// Where background threads report; set by `attach`.
    messages: Option<Sender<Message>>,
    prompt: Option<Prompt>,
    palette: Option<Palette>,
    status: String,
    clipboard: Clipboard,
    quit: bool,
    view: view::State,
    mouse: mouse::State,
    /// Query and case sensitivity, reused by "find next".
    last_search: Option<(String, bool)>,
    languages: Registry,
    highlighter: Highlighter,
    theme: Theme,
    /// Language servers and what is expected from them.
    code: code::Code,
    popup: Option<Completion>,
    menu: Option<Menu>,
    settings: Option<SettingsWindow>,
    market: market::State,
    session: session::State,
    git_panel: Option<GitPanel>,
    info: info::State,
    /// A save waiting for the document to be formatted.
    formatting: Option<format::Waiting>,
    /// The fixes listed in the menu.
    fixes: Option<fixes::Fixes>,
    /// Where deleted files go; without it, they are removed for good.
    trash: Option<crate::recycle::Trash>,
    /// The name under the pointer while Ctrl is held.
    link: Option<link::Link>,
    /// Definitions searched for without a server.
    lookups: lookup::Lookups,
    /// Ticket of the completion request still wanted.
    awaited: Option<u64>,
    /// A completion to request after synchronisation: trigger and "asked by hand".
    wanted: Option<(Option<char>, bool)>,
}

impl App {
    pub fn new(config: Config, clipboard: Clipboard) -> Self {
        let (keymap, errors) = Keymap::new(&config);
        let workspace = Workspace::new(config.editor.tab_width, config.editor.insert_spaces);
        // A theme of the user's own is read later, with their other files.
        let theme = Theme::load(&config.ui.theme, None).0;
        let (explorer_width, terminal_height) = (config.explorer.width, config.terminal.height);
        let mut app = Self {
            explorer_width,
            terminal_height,
            warned: HashMap::new(),
            idle: HashMap::new(),
            ai: Default::default(),
            searcher: Searcher::default(),
            git: Default::default(),
            pictures: Default::default(),
            vim: None,
            folder: None,
            config,
            keymap,
            workspace,
            tree: None,
            tree_visible: false,
            focus: Focus::Editor,
            terminals: Panel::default(),
            for_claude_later: None,
            side_width: None,
            messages: None,
            prompt: None,
            palette: None,
            status: String::new(),
            clipboard,
            quit: false,
            view: Default::default(),
            mouse: Default::default(),
            last_search: None,
            languages: Registry::builtin(),
            highlighter: Highlighter::default(),
            theme,
            code: Default::default(),
            popup: None,
            menu: None,
            settings: None,
            market: Default::default(),
            session: Default::default(),
            git_panel: None,
            info: Default::default(),
            formatting: None,
            fixes: None,
            trash: None,
            link: None,
            lookups: Default::default(),
            awaited: None,
            wanted: None,
        };
        errors.iter().for_each(|e| app.notify(e));
        app.view.wrap = app.config.editor.word_wrap;
        app.set_controls();
        app
    }

    /// How to start language servers; without it, none is used.
    pub fn set_connector(&mut self, connector: Connector) {
        self.code.manager.set_connector(connector);
    }

    pub fn set_trash(&mut self, trash: crate::recycle::Trash) {
        self.trash = Some(trash);
    }

    /// Ends the terminals and waits for the language servers to exit.
    pub fn shutdown(&mut self) {
        self.save_session();
        self.terminals = Panel::default();
        self.code.manager.shutdown();
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// The terminal reports Command: show it in the shortcuts.
    pub fn set_command_key(&mut self, on: bool) {
        self.keymap.show_command(on);
    }

    /// The application has a window of its own rather than a terminal: the mouse
    /// always works, tabs are taller and every shortcut arrives; `command` tells
    /// whether the keyboard has a Command key.
    pub fn in_window(&mut self, command: bool) {
        self.view.window = true;
        self.keymap.show_in_window(command);
    }

    pub fn windowed(&self) -> bool {
        self.view.window
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// The focused document.
    pub fn doc(&self) -> &Document {
        self.workspace.doc()
    }

    fn doc_mut(&mut self) -> &mut Document {
        self.workspace.doc_mut()
    }

    /// The focused tab.
    pub fn view(&self) -> &View {
        self.workspace.view()
    }

    /// Tabs in the focused pane.
    pub fn tab_count(&self) -> usize {
        self.workspace.pane().views.len()
    }

    /// The explorer, when shown.
    pub fn explorer(&self) -> Option<&Explorer> {
        self.tree.as_ref().filter(|_| self.tree_visible)
    }

    pub fn explorer_focused(&self) -> bool {
        self.focus == Focus::Explorer
    }

    pub fn terminals(&self) -> &Panel {
        &self.terminals
    }

    pub fn terminal_focused(&self) -> bool {
        self.focus == Focus::Terminal
    }

    pub fn palette(&self) -> Option<&Palette> {
        self.palette.as_ref()
    }

    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    /// Adds a message to the status bar (cleared by the next key press).
    pub fn notify(&mut self, message: &str) {
        if !self.status.is_empty() {
            self.status.push_str(" · ");
        }
        self.status.push_str(message);
    }

    /// Moves to a one-based line and column and scrolls there.
    pub fn doc_goto(&mut self, line: usize, col: usize) {
        self.doc_mut().goto(line, col);
        self.reveal();
    }

    fn context(&self) -> Context {
        let window = self.settings.is_some() || self.market().is_some() || self.git_panel.is_some();
        if self.menu.is_some() || window || self.palette.is_some() {
            Context::List
        } else if self.prompt.is_some() {
            Context::Prompt
        } else if self.popup.is_some() {
            Context::Completion
        } else {
            match self.focus {
                Focus::Editor => match self.vim_mode() {
                    None => Context::Editor,
                    Some(Mode::Insert) => Context::VimInsert,
                    Some(_) => Context::VimNormal,
                },
                Focus::Explorer => Context::Explorer,
                Focus::Terminal => Context::Terminal,
            }
        }
    }

    /// Whether a key does more than typing where the focus is: a window uses it
    /// to tell shortcuts from the characters some keyboards write with Option.
    pub fn is_shortcut(&self, key: KeyEvent) -> bool {
        use Action::{InsertChar, TerminalKey, VimKey};
        let bound = self.keymap.resolve(self.context(), key);
        self.capturing()
            || !matches!(bound, None | Some(InsertChar(_) | TerminalKey(_) | VimKey(_)))
    }

    pub fn handle(&mut self, event: Event) {
        let before = (self.view().doc, self.doc().revision());
        let typing = matches!(event, Event::Key(_) | Event::Paste(_));
        if matches!(event, Event::Key(_) | Event::Paste(_) | Event::Resize(..)) {
            self.link = None;
            self.close_info();
        }
        if matches!(event, Event::Resize(..)) {
            self.menu = None;
        }
        let action = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                self.status.clear();
                match self.capturing() {
                    // The key itself is wanted, whatever it usually does.
                    true => {
                        self.capture_key(key);
                        None
                    }
                    false => self.keymap.resolve(self.context(), key),
                }
            }
            Event::Paste(text) => {
                self.status.clear();
                Some(Action::InsertText(text))
            }
            Event::Mouse(mouse) if self.config.editor.mouse || self.view.window => {
                self.mouse_action(mouse)
            }
            Event::Resize(..) => {
                self.view.follow = true;
                None
            }
            _ => None,
        };
        if let Some(action) = action {
            self.dispatch(action);
            self.settle_vim();
        }
        if self.view.follow {
            self.reveal();
        }
        if self.view.follow_list {
            self.reveal_lists();
        }
        self.sync_documents();
        self.send_wanted();
        self.suggest_after(before, typing);
    }
}
