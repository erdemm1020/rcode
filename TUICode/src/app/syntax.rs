//! Languages and theme, document synchronisation, and background messages.
use super::App;
use crate::config::Editor;
use crate::lsp::{Incoming, Snapshot};
use crate::project::Reply;
use crate::syntax::{Highlighter, Language, Parsed, Registry};
use crate::terminal::Signal;
use crate::text::Document;
use crate::theme::Theme;
use ratatui::crossterm::event::Event;
use std::path::Path;
use std::sync::mpsc::Sender;

/// Everything that wakes the main loop.
pub enum Message {
    Input(Event),
    /// The terminal can no longer be read.
    InputClosed(std::io::Error),
    Parsed(Box<Parsed>),
    Server(Incoming),
    Search(Reply),
    Definitions(crate::project::Found),
    Picture(Box<crate::images::Reply>),
    Git(Box<crate::git::Reply>),
    /// The pointer has rested: the number of that rest.
    Rested(u64),
    /// What came from the online theme market.
    Market(super::market::Reply),
    Ai(crate::ai::Reply),
    /// From the terminal with this number.
    Terminal(usize, Signal),
}

/// Indentation and typing help: the language's choices over the settings.
fn habits(doc: &mut Document, language: Option<&Language>, editor: &Editor) {
    let mut rules = language.map_or_else(Language::plain_rules, Language::rules);
    rules.auto_close = editor.auto_close;
    rules.auto_indent = editor.auto_indent;
    doc.rules = rules;
    doc.tab_width = language.and_then(|l| l.tab_width).unwrap_or(editor.tab_width);
    doc.insert_spaces = language.and_then(|l| l.insert_spaces).unwrap_or(editor.insert_spaces);
}

impl App {
    /// True when the colour values of a document are shown in their colour.
    pub fn previews_colors(&self, doc: usize) -> bool {
        let name = self.highlighter.language(doc);
        let language = name.and_then(|n| self.languages.languages().iter().find(|l| l.name == n));
        self.config.editor.color_preview && language.is_some_and(|l| l.color_preview)
    }

    /// Starts the background threads, which report through `messages`.
    pub fn attach(&mut self, messages: Sender<Message>) {
        self.messages = Some(messages.clone());
        let answered = messages.clone();
        self.git.worker.start(move |reply| {
            let _ = answered.send(Message::Git(Box::new(reply)));
        });
        self.start_ai(messages.clone());
        self.start_info(messages.clone());
        self.start_lookups(messages.clone());
        let pictured = messages.clone();
        self.pictures.worker.start(move |reply| {
            let _ = pictured.send(Message::Picture(Box::new(reply)));
        });
        let found = messages.clone();
        self.searcher.start(move |reply| {
            let _ = found.send(Message::Search(reply));
        });
        let servers = messages.clone();
        self.code.manager.start(move |incoming| {
            let _ = servers.send(Message::Server(incoming));
        });
        self.highlighter.start(move |parsed| {
            // Fails only while quitting.
            let _ = messages.send(Message::Parsed(Box::new(parsed)));
        });
        self.refresh_git();
        self.sync_documents();
    }

    /// Reads `themes/` and `languages/` in the configuration folder.
    pub fn load_user_files(&mut self, folder: &Path) {
        self.folder = Some(folder.to_path_buf());
        let (languages, errors) = Registry::load(Some(&folder.join("languages")));
        self.languages = languages;
        let (theme, error) = Theme::load(&self.config.ui.theme, Some(&folder.join("themes")));
        self.theme = theme;
        errors.iter().chain(&error).for_each(|e| self.notify(e));
    }

    pub fn receive(&mut self, message: Message) {
        match message {
            Message::Input(event) => self.handle(event),
            Message::Parsed(parsed) => {
                if let Some(error) = self.highlighter.receive(*parsed) {
                    self.notify(&error);
                }
                self.sync_documents();
            }
            Message::Terminal(id, signal) => self.terminal_signal(id, signal),
            Message::Search(reply) => self.search_reply(reply),
            Message::Definitions(found) => {
                self.definitions_found(found);
                if self.view.follow {
                    self.reveal();
                }
                if self.view.follow_list {
                    self.reveal_lists();
                }
                self.sync_documents();
            }
            Message::Ai(reply) => self.suggestion_reply(reply),
            Message::Rested(number) => {
                self.rested(number);
                self.sync_documents();
            }
            Message::Market(reply) => self.market_reply(reply),
            Message::Picture(reply) => self.picture_reply(*reply),
            Message::Git(reply) => {
                self.git_reply(*reply);
                if self.view.follow {
                    self.reveal();
                }
                self.sync_documents();
            }
            Message::Server(incoming) => {
                if let Some(event) = self.code.manager.receive(incoming) {
                    self.server_event(event);
                    if self.view.follow {
                        self.reveal();
                    }
                    if self.view.follow_list {
                        self.reveal_lists();
                    }
                    self.sync_documents();
                }
            }
            // The main loop stops on this one.
            Message::InputClosed(_) => {}
        }
    }

    /// True while a result is expected from the parsing thread.
    pub fn parsing(&self) -> bool {
        self.highlighter.parsing()
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn highlighter(&self) -> &Highlighter {
        &self.highlighter
    }

    /// Gives every document the indentation and typing habits of its language,
    /// after the settings changed.
    pub(super) fn apply_habits(&mut self) {
        let editor = &self.config.editor;
        for (_, doc) in self.workspace.documents_mut() {
            let language = doc.path().and_then(|p| self.languages.detect(p));
            habits(doc, language, editor);
        }
    }

    /// Tells the highlighter and the language servers about new, changed and
    /// closed documents.
    pub(super) fn sync_documents(&mut self) {
        let editor = &self.config.editor;
        let opened = self.tree.as_ref().map(|t| t.root());
        let mut notices = Vec::new();
        for (id, doc) in self.workspace.documents_mut() {
            let edits = doc.take_edits();
            let language = doc.path().and_then(|p| self.languages.detect(p));
            if self.highlighter.sync(id, language, doc.rope(), edits.as_deref()) {
                habits(doc, language, editor);
            }
            if self.config.lsp.enabled {
                let snapshot = Snapshot {
                    id,
                    path: doc.path(),
                    language,
                    rope: doc.rope(),
                    edits: edits.as_deref(),
                    saves: doc.save_count(),
                };
                notices.extend(self.code.manager.sync(snapshot, opened));
            }
        }
        let workspace = &self.workspace;
        self.highlighter.retain(|id| workspace.is_open(id));
        self.code.manager.retain(|id| workspace.is_open(id));
        self.sync_git();
        notices.iter().for_each(|n| self.notify(n));
    }
}
