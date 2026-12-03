//! Which server handles which document, and keeping it informed.
use super::client::{Client, Incoming, Reply};
use super::connection::{Connector, root_for};
use super::position::Encoding;
use super::protocol::Diagnostic;
use super::uri::path_to_uri;
use crate::syntax::Language;
use crate::text::TextEdit;
use crate::workspace::identity;
use ropey::Rope;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Larger files are not sent to servers.
const MAX_BYTES: usize = 16 * 1024 * 1024;
pub(super) const NO_SERVER: &str = "Aucun serveur de langage pour ce fichier";
pub(super) const STARTING: &str = "Le serveur de langage démarre encore";

/// The state of a document at synchronisation time.
pub struct Snapshot<'a> {
    pub id: usize,
    pub path: Option<&'a Path>,
    pub language: Option<&'a Language>,
    pub rope: &'a Rope,
    /// Changes since the last call; `None`: too many to list.
    pub edits: Option<&'a [TextEdit]>,
    pub saves: u64,
}

/// A server is shared by the languages using the same command in the same folder.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Key(String, Vec<String>, PathBuf);

pub(super) struct Open {
    pub server: u64,
    /// The document's path as it was, and its comparable form.
    source: PathBuf,
    pub path: PathBuf,
    pub uri: String,
    /// `None` until the server received the text.
    pub version: Option<i64>,
    saves: u64,
}

#[derive(Default)]
pub struct Manager {
    connector: Option<Connector>,
    reply: Option<Reply>,
    pub(super) servers: HashMap<u64, (Key, Client)>,
    /// Servers that could not start or stopped: not retried until a restart.
    pub(super) failed: HashMap<Key, u64>,
    pub(super) documents: HashMap<usize, Open>,
    pub(super) diagnostics: HashMap<PathBuf, (u64, Vec<Diagnostic>)>,
    last_server: u64,
    pub(super) last_ticket: u64,
}

impl Manager {
    pub fn set_connector(&mut self, connector: Connector) {
        self.connector = Some(connector);
    }

    /// Without this, no server is ever started.
    pub fn start(&mut self, reply: impl Fn(Incoming) + Send + Sync + 'static) {
        self.reply = Some(Arc::new(reply));
    }

    /// The server for a document, started if needed, and a message if it cannot
    /// be. `None` when servers are not available at all.
    fn server(
        &mut self,
        language: &Language,
        path: &Path,
        opened: Option<&Path>,
    ) -> Option<(u64, Option<String>)> {
        let (connect, reply, server) =
            (self.connector.as_ref()?, self.reply.clone()?, language.server.as_ref()?);
        let root = root_for(path, &language.roots, opened);
        let key = Key(server.command.clone(), server.args.clone(), root.clone());
        if let Some((&id, _)) = self.servers.iter().find(|s| s.1.0 == key) {
            return Some((id, None));
        }
        if let Some(&id) = self.failed.get(&key) {
            return Some((id, None));
        }
        self.last_server += 1;
        let id = self.last_server;
        match connect(server, &root) {
            Ok(connection) => {
                let client = Client::start(id, &server.command, connection, &root, reply);
                self.servers.insert(id, (key, client));
                Some((id, None))
            }
            Err(e) => {
                self.failed.insert(key, id);
                let problem = match e.kind() {
                    std::io::ErrorKind::NotFound => "introuvable".to_string(),
                    _ => format!("inutilisable ({e})"),
                };
                let message = format!(
                    "Serveur « {} » {problem} : pas de complétion ni de diagnostics ({})",
                    server.command, language.name
                );
                Some((id, Some(message)))
            }
        }
    }

    fn close(&mut self, id: usize) {
        if let Some(open) = self.documents.remove(&id)
            && open.version.is_some()
            && let Some((_, client)) = self.servers.get(&open.server)
        {
            let params = json!({"textDocument": {"uri": open.uri}});
            client.notify("textDocument/didClose", params);
            // Another document may show the same file.
            self.diagnostics.remove(&open.path);
        }
    }

    /// Tells the servers what happened to a document. Returns a message to show.
    pub fn sync(&mut self, doc: Snapshot, opened: Option<&Path>) -> Option<String> {
        let wanted = doc
            .path
            .zip(doc.language.filter(|l| l.server.is_some()))
            .filter(|_| doc.rope.len_bytes() <= MAX_BYTES);
        let moved = |open: &Open| wanted.is_none_or(|(path, _)| path != open.source);
        if self.documents.get(&doc.id).is_some_and(moved) {
            self.close(doc.id);
        }
        let (path, language) = wanted?;
        let mut notice = None;
        if !self.documents.contains_key(&doc.id) {
            let source = path.to_path_buf();
            let path = identity(path);
            let (server, message) = self.server(language, &path, opened)?;
            // Recorded even without a server, so that nothing is tried twice.
            let uri = path_to_uri(&path);
            let open = Open { server, source, path, uri, version: None, saves: doc.saves };
            self.documents.insert(doc.id, open);
            notice = message;
        }
        if notice.is_some() {
            return notice;
        }
        let open = self.documents.get_mut(&doc.id)?;
        let (_, client) = self.servers.get(&open.server)?;
        let capabilities = client.capabilities.as_ref()?;
        match open.version {
            None => {
                open.version = Some(1);
                let id =
                    language.language_id.clone().unwrap_or_else(|| language.name.to_lowercase());
                // The protocol distinguishes the JSX dialect by its name.
                let jsx = path.extension().is_some_and(|e| e == "jsx");
                let id = if jsx { "javascriptreact".into() } else { id };
                client.notify(
                    "textDocument/didOpen",
                    json!({"textDocument": {
                        "uri": open.uri, "languageId": id, "version": 1,
                        "text": doc.rope.to_string(),
                    }}),
                );
            }
            Some(version) => {
                if capabilities.sync > 0 && doc.edits.is_none_or(|e| !e.is_empty()) {
                    open.version = Some(version + 1);
                    let changes = match doc.edits.filter(|_| capabilities.sync == 2) {
                        Some(edits) => {
                            edits.iter().map(|e| change(e, capabilities.encoding)).collect()
                        }
                        None => vec![json!({"text": doc.rope.to_string()})],
                    };
                    client.notify(
                        "textDocument/didChange",
                        json!({
                            "textDocument": {"uri": open.uri, "version": version + 1},
                            "contentChanges": changes,
                        }),
                    );
                }
                if open.saves != doc.saves && capabilities.save {
                    let params = json!({"textDocument": {"uri": open.uri}});
                    client.notify("textDocument/didSave", params);
                }
            }
        }
        open.saves = doc.saves;
        None
    }

    /// Closes the documents the editor no longer has.
    pub fn retain(&mut self, open: impl Fn(usize) -> bool) {
        let closed: Vec<usize> = self.documents.keys().copied().filter(|&id| !open(id)).collect();
        closed.into_iter().for_each(|id| self.close(id));
    }

    /// Stops every server; they start again at the next synchronisation.
    pub fn restart(&mut self) {
        self.servers.clear();
        self.failed.clear();
        self.documents.clear();
        self.diagnostics.clear();
    }

    pub(super) fn of(&self, doc: usize) -> Option<(&Open, &Client)> {
        let open = self.documents.get(&doc)?;
        Some((open, &self.servers.get(&open.server)?.1))
    }

    /// Stops every server, waiting for them: used when quitting.
    pub fn shutdown(&mut self) {
        let stopping: Vec<_> = self.servers.drain().filter_map(|(_, mut s)| s.1.stop()).collect();
        for thread in stopping {
            let _ = thread.join();
        }
    }

    /// Characters after which the server wants to be asked for completions.
    pub fn is_trigger(&self, doc: usize, c: char) -> bool {
        let capabilities = self.of(doc).and_then(|(_, c)| c.capabilities.as_ref());
        capabilities.is_some_and(|k| k.triggers.contains(&c))
    }

    /// Diagnostics of a document, once its server has published some.
    pub fn diagnostics(&self, doc: usize) -> Option<(&[Diagnostic], Encoding)> {
        let (open, client) = self.of(doc)?;
        let (_, list) = self.diagnostics.get(&open.path)?;
        Some((list, client.capabilities.as_ref()?.encoding))
    }

    /// Every diagnostic known, including those of files not open.
    pub fn all_diagnostics(&self) -> impl Iterator<Item = (&Path, &Diagnostic, Encoding)> {
        self.diagnostics
            .iter()
            .filter_map(|(path, (server, list))| {
                let encoding = self.servers.get(server)?.1.capabilities.as_ref()?.encoding;
                Some(list.iter().map(move |d| (path.as_path(), d, encoding)))
            })
            .flatten()
    }

    /// A long task of a server, such as indexing.
    pub fn progress(&self) -> Option<&str> {
        self.servers.values().find_map(|s| s.1.progress.values().next()).map(String::as_str)
    }
}

/// One incremental change, in the server's units.
fn change(edit: &TextEdit, encoding: Encoding) -> Value {
    let (start, end) = match encoding {
        Encoding::Utf8 => (edit.start.1, edit.old_end.1),
        Encoding::Utf16 => (edit.start_utf16, edit.old_end_utf16),
    };
    json!({
        "range": {
            "start": {"line": edit.start.0, "character": start},
            "end": {"line": edit.old_end.0, "character": end},
        },
        "text": edit.text,
    })
}
