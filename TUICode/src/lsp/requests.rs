//! What the editor asks a server.
use super::client::Kind;
use super::manager::{Manager, NO_SERVER, STARTING};
use super::position::to_position;
use ropey::Rope;
use serde_json::{Value, json};

pub enum Ask {
    /// With the character that triggered it, if any.
    Completion(Option<char>),
    /// Details of a completion item.
    Resolve(Value),
    Definition,
    /// The definition of what the pointer is on: failures stay silent.
    Hover,
    References,
    Rename(String),
    /// Type and documentation of what is at the cursor.
    Info,
    /// The whole document, indented this way.
    Format {
        tab_size: usize,
        spaces: bool,
    },
    /// Fixes for the text from the cursor to this char.
    Actions(usize),
    /// A command of a fix the user chose: `{command, arguments}`.
    Command(Value),
}

impl Manager {
    /// Why a request about a document cannot be sent now.
    pub fn check(&self, doc: usize) -> Result<(), &'static str> {
        let (open, client) = self.of(doc).ok_or(NO_SERVER)?;
        let ready = client.capabilities.is_some() && open.version.is_some();
        ready.then_some(()).ok_or(STARTING)
    }

    /// Sends a request about the char `cursor` of a document. Returns its ticket.
    pub fn request(
        &mut self,
        doc: usize,
        ask: Ask,
        rope: &Rope,
        cursor: usize,
    ) -> Result<u64, &'static str> {
        self.check(doc)?;
        let open = self.documents.get(&doc).ok_or(NO_SERVER)?;
        let (_, client) = self.servers.get_mut(&open.server).ok_or(NO_SERVER)?;
        let capabilities = client.capabilities.clone().ok_or(STARTING)?;
        let position = to_position(rope, cursor, capabilities.encoding);
        let at = json!({
            "textDocument": {"uri": open.uri},
            "position": {"line": position.line, "character": position.character},
        });
        let (method, kind, supported, params) = match ask {
            Ask::Completion(trigger) => {
                let mut params = at;
                params["context"] = match trigger {
                    Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string()}),
                    None => json!({"triggerKind": 1}),
                };
                ("textDocument/completion", Kind::Completion, capabilities.completion, params)
            }
            Ask::Resolve(item) => {
                ("completionItem/resolve", Kind::Resolve, capabilities.resolve, item)
            }
            Ask::Definition => {
                ("textDocument/definition", Kind::Definition, capabilities.definition, at)
            }
            Ask::Hover => ("textDocument/definition", Kind::Hover, capabilities.definition, at),
            Ask::References => {
                let mut params = at;
                params["context"] = json!({"includeDeclaration": true});
                ("textDocument/references", Kind::References, capabilities.references, params)
            }
            Ask::Info => ("textDocument/hover", Kind::Info, capabilities.hover, at),
            Ask::Format { tab_size, spaces } => {
                let params = json!({
                    "textDocument": {"uri": open.uri},
                    "options": {"tabSize": tab_size, "insertSpaces": spaces},
                });
                ("textDocument/formatting", Kind::Format, capabilities.formatting, params)
            }
            Ask::Actions(end) => {
                let end = to_position(rope, end.max(cursor), capabilities.encoding);
                let near: Vec<Value> = self
                    .diagnostics
                    .get(&open.path)
                    .map_or(&[][..], |d| d.1.as_slice())
                    .iter()
                    .filter(|d| d.start.line <= end.line && d.end.line >= position.line)
                    .map(|d| d.raw.clone())
                    .collect();
                let params = json!({
                    "textDocument": {"uri": open.uri},
                    "range": {
                        "start": {"line": position.line, "character": position.character},
                        "end": {"line": end.line, "character": end.character},
                    },
                    "context": {"diagnostics": near},
                });
                ("textDocument/codeAction", Kind::Actions, capabilities.actions, params)
            }
            Ask::Command(command) => {
                client.expects_edit = true;
                let params = json!({
                    "command": command["command"],
                    "arguments": command["arguments"],
                });
                ("workspace/executeCommand", Kind::Command, true, params)
            }
            Ask::Rename(name) => {
                let mut params = at;
                params["newName"] = json!(name);
                ("textDocument/rename", Kind::Rename, capabilities.rename, params)
            }
        };
        if !supported {
            return Err("Non pris en charge par ce serveur de langage");
        }
        if matches!(kind, Kind::Completion | Kind::Hover | Kind::Info) {
            client.cancel(kind);
        }
        self.last_ticket += 1;
        client.request(method, params, kind, self.last_ticket);
        Ok(self.last_ticket)
    }
}
