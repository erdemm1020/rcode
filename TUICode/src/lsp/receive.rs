//! What a server sends back.
use super::client::{Capabilities, Incoming, Kind};
use super::manager::Manager;
use super::position::Encoding;
use super::protocol::{self, CompletionItem, Location, TextChange, WorkspaceEdit};
use super::uri::uri_to_path;
use crate::workspace::identity;
use serde_json::json;

pub enum Event {
    /// A server is ready: documents can be sent to it.
    Ready,
    Completion {
        ticket: u64,
        items: Vec<CompletionItem>,
        incomplete: bool,
        encoding: Encoding,
    },
    Resolved {
        ticket: u64,
        changes: Vec<TextChange>,
        encoding: Encoding,
    },
    Locations {
        ticket: u64,
        locations: Vec<Location>,
        encoding: Encoding,
    },
    Rename {
        ticket: u64,
        edit: WorkspaceEdit,
        encoding: Encoding,
    },
    Notice(String),
}

impl Manager {
    /// Handles a message from a server.
    pub fn receive(&mut self, incoming: Incoming) -> Option<Event> {
        let id = incoming.server;
        let (_, client) = self.servers.get_mut(&id)?;
        let message = match incoming.message {
            Ok(message) => message,
            Err(reason) => {
                let (key, client) = self.servers.remove(&id)?;
                self.failed.insert(key, id);
                self.diagnostics.retain(|_, d| d.0 != id);
                let reason = if reason.is_empty() { "connexion fermée".into() } else { reason };
                return Some(Event::Notice(format!(
                    "Serveur « {} » arrêté : {reason}",
                    client.name
                )));
            }
        };
        let params = &message["params"];
        if let Some(method) = message["method"].as_str() {
            if let Some(request) = message.get("id") {
                client.answer(request, method, params);
                return None;
            }
            match method {
                "textDocument/publishDiagnostics" => {
                    let path = identity(&uri_to_path(params["uri"].as_str()?)?);
                    let list = protocol::diagnostics(&params["diagnostics"]);
                    self.diagnostics.insert(path, (id, list));
                }
                "$/progress" => {
                    let token = params["token"].to_string();
                    match params["value"]["kind"].as_str() {
                        Some("begin") => {
                            let title = params["value"]["title"].as_str().unwrap_or("travail");
                            client.progress.insert(token, format!("{} : {title}", client.name));
                        }
                        Some("end") => {
                            client.progress.remove(&token);
                        }
                        _ => {}
                    }
                }
                "window/showMessage" if params["type"] == 1 => {
                    let text = params["message"].as_str()?;
                    return Some(Event::Notice(format!("{} : {text}", client.name)));
                }
                _ => {}
            }
            return None;
        }
        let (kind, ticket) = client.pending.remove(&message["id"].as_u64()?)?;
        if let Some(error) = message.get("error") {
            // -32800 cancelled, -32801 outdated: nothing worth saying.
            let silent = kind == Kind::Completion
                || kind == Kind::Resolve
                || kind == Kind::Hover
                || matches!(error["code"].as_i64(), Some(-32801 | -32800));
            let text = error["message"].as_str().unwrap_or("erreur");
            return (!silent).then(|| Event::Notice(format!("{} : {text}", client.name)));
        }
        let result = &message["result"];
        if kind == Kind::Initialize {
            // Also the answer to `shutdown`, which carries nothing.
            if client.capabilities.is_some() || result.is_null() {
                return None;
            }
            client.capabilities = Some(Capabilities::read(result));
            client.notify("initialized", json!({}));
            return Some(Event::Ready);
        }
        let encoding = client.capabilities.as_ref()?.encoding;
        Some(match kind {
            Kind::Completion => {
                let (items, incomplete) = protocol::completion(result);
                Event::Completion { ticket, items, incomplete, encoding }
            }
            Kind::Resolve => {
                let changes = protocol::changes(&result["additionalTextEdits"]);
                Event::Resolved { ticket, changes, encoding }
            }
            Kind::Definition | Kind::Hover | Kind::References => {
                Event::Locations { ticket, locations: protocol::locations(result), encoding }
            }
            Kind::Rename => {
                Event::Rename { ticket, edit: protocol::workspace_edit(result), encoding }
            }
            Kind::Initialize => return None,
        })
    }
}
