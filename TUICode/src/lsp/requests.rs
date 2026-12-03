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
            Ask::Rename(name) => {
                let mut params = at;
                params["newName"] = json!(name);
                ("textDocument/rename", Kind::Rename, capabilities.rename, params)
            }
        };
        if !supported {
            return Err("Non pris en charge par ce serveur de langage");
        }
        if matches!(kind, Kind::Completion | Kind::Hover) {
            client.cancel(kind);
        }
        self.last_ticket += 1;
        client.request(method, params, kind, self.last_ticket);
        Ok(self.last_ticket)
    }
}
