//! One running server: its threads, requests and abilities.
use super::connection::Connection;
use super::position::Encoding;
use super::transport::{read_message, write_message};
use super::uri::path_to_uri;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Time given to a server to exit before it is killed.
const GRACE: Duration = Duration::from_millis(300);

/// Something a server sent, or the reason it stopped.
pub struct Incoming {
    pub(super) server: u64,
    pub(super) message: Result<Value, String>,
}

pub(super) type Reply = Arc<dyn Fn(Incoming) + Send + Sync>;

/// What a pending request is for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Initialize,
    Completion,
    Resolve,
    Definition,
    Hover,
    References,
    Rename,
    Info,
    Format,
    Actions,
    Command,
}

#[derive(Clone)]
pub(super) struct Capabilities {
    pub encoding: Encoding,
    /// 0: no synchronisation, 1: whole text, 2: changes.
    pub sync: u64,
    pub save: bool,
    pub completion: bool,
    pub triggers: Vec<char>,
    pub resolve: bool,
    pub definition: bool,
    pub references: bool,
    pub rename: bool,
    pub hover: bool,
    pub formatting: bool,
    pub actions: bool,
}

impl Capabilities {
    pub fn read(result: &Value) -> Self {
        let c = &result["capabilities"];
        // `offsetEncoding` is clangd's older way to say it.
        let encoding = c["positionEncoding"].as_str().or(result["offsetEncoding"].as_str());
        let sync = &c["textDocumentSync"];
        let provided = |key: &str| c[key].as_bool().unwrap_or(c[key].is_object());
        let triggers = c["completionProvider"]["triggerCharacters"].as_array();
        Self {
            encoding: match encoding {
                Some("utf-8") => Encoding::Utf8,
                _ => Encoding::Utf16,
            },
            sync: sync.as_u64().or_else(|| sync["change"].as_u64()).unwrap_or(0),
            save: sync["save"].as_bool().unwrap_or(sync["save"].is_object()),
            completion: c["completionProvider"].is_object(),
            triggers: triggers
                .into_iter()
                .flatten()
                .filter_map(|t| t.as_str()?.chars().next())
                .collect(),
            resolve: c["completionProvider"]["resolveProvider"].as_bool().unwrap_or(false),
            definition: provided("definitionProvider"),
            references: provided("referencesProvider"),
            rename: provided("renameProvider"),
            hover: provided("hoverProvider"),
            formatting: provided("documentFormattingProvider"),
            actions: provided("codeActionProvider"),
        }
    }
}

pub(super) struct Client {
    pub name: String,
    pub root: PathBuf,
    /// `None` until the server has answered the initialisation.
    pub capabilities: Option<Capabilities>,
    /// Titles of the long tasks under way.
    pub progress: BTreeMap<String, String>,
    /// Request id -> purpose and the editor's ticket.
    pub pending: HashMap<u64, (Kind, u64)>,
    /// A command the user chose is running: its changes are wanted.
    pub expects_edit: bool,
    writer: Option<Sender<Value>>,
    child: Option<Child>,
    last_id: u64,
}

impl Client {
    pub fn start(id: u64, name: &str, connection: Connection, root: &Path, reply: Reply) -> Self {
        let Connection { reader, mut writer, errors, child } = connection;
        let (sender, outgoing) = channel::<Value>();
        // A thread writes, so that a busy server never blocks the editor.
        thread::spawn(move || {
            for message in outgoing {
                if write_message(&mut writer, &message).is_err() {
                    break;
                }
            }
        });
        let last_error = Arc::new(Mutex::new(String::new()));
        let (done, errors_read) = channel::<()>();
        if let Some(errors) = errors {
            let last = last_error.clone();
            thread::spawn(move || {
                let _done = done;
                for line in BufReader::new(errors).lines().map_while(Result::ok) {
                    if let (false, Ok(mut last)) = (line.trim().is_empty(), last.lock()) {
                        *last = line;
                    }
                }
            });
        }
        thread::spawn(move || {
            let mut input = BufReader::new(reader);
            let reason = loop {
                match read_message(&mut input) {
                    Ok(Some(message)) => reply(Incoming { server: id, message: Ok(message) }),
                    Ok(None) => break String::new(),
                    Err(e) => break e.to_string(),
                }
            };
            // The last error line usually explains why.
            let _ = errors_read.recv_timeout(GRACE);
            let said = last_error.lock().map(|l| l.clone()).unwrap_or_default();
            let reason = if said.is_empty() { reason } else { said };
            reply(Incoming { server: id, message: Err(reason) });
        });
        let mut client = Self {
            name: name.to_string(),
            root: root.to_path_buf(),
            capabilities: None,
            progress: BTreeMap::new(),
            pending: HashMap::new(),
            expects_edit: false,
            writer: Some(sender),
            child,
            last_id: 0,
        };
        client.initialize();
        client
    }

    fn initialize(&mut self) {
        let root = path_to_uri(&self.root);
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": {"name": "rcode"},
            "rootPath": self.root.to_string_lossy(),
            "rootUri": root,
            "workspaceFolders": [{"uri": root, "name": "root"}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-8", "utf-16"]},
                "offsetEncoding": ["utf-8", "utf-16"],
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "completion": {"contextSupport": true, "completionItem": {
                        "snippetSupport": false,
                        "insertReplaceSupport": true,
                        "resolveSupport": {"properties": ["additionalTextEdits"]},
                    }},
                    "publishDiagnostics": {},
                    "definition": {"linkSupport": true},
                    "references": {},
                    "rename": {},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "formatting": {},
                    "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet":
                        ["", "quickfix", "refactor", "source", "source.organizeImports"]}}},
                },
                "workspace": {
                    "configuration": true,
                    "workspaceFolders": true,
                    "workspaceEdit": {"documentChanges": true},
                    "applyEdit": true,
                    "executeCommand": {},
                },
                "window": {"workDoneProgress": true},
            },
        });
        self.request("initialize", params, Kind::Initialize, 0);
    }

    pub fn send(&self, message: Value) {
        if let Some(writer) = &self.writer {
            // Fails only once the server is gone, which the reader reports.
            let _ = writer.send(message);
        }
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    pub fn request(&mut self, method: &str, params: Value, kind: Kind, ticket: u64) {
        self.last_id += 1;
        let id = self.last_id;
        self.pending.insert(id, (kind, ticket));
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    /// Forgets the requests of one kind, telling the server to stop working on them.
    pub fn cancel(&mut self, kind: Kind) {
        let old: Vec<u64> = self.pending.iter().filter(|p| p.1.0 == kind).map(|p| *p.0).collect();
        for id in old {
            self.pending.remove(&id);
            self.notify("$/cancelRequest", json!({"id": id}));
        }
    }

    pub fn accept_edit(&self, id: &Value) {
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": {"applied": true}}));
    }

    /// Answers the requests a server makes to the editor.
    pub fn answer(&self, id: &Value, method: &str, params: &Value) {
        let result = match method {
            // No settings: one empty answer per item asked.
            "workspace/configuration" => {
                let count = params["items"].as_array().map_or(0, Vec::len);
                Some(Value::Array(vec![Value::Null; count]))
            }
            "workspace/workspaceFolders" => {
                Some(json!([{"uri": path_to_uri(&self.root), "name": "root"}]))
            }
            "client/registerCapability"
            | "client/unregisterCapability"
            | "window/workDoneProgress/create" => Some(Value::Null),
            // Reached only for changes nobody asked for.
            "workspace/applyEdit" => Some(json!({"applied": false})),
            _ => None,
        };
        self.send(match result {
            Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            None => json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": "method not found"}}),
        });
    }
}

impl Client {
    /// Asks the server to leave. The returned thread ends once it is gone.
    pub fn stop(&mut self) -> Option<JoinHandle<()>> {
        self.writer.as_ref()?;
        self.request("shutdown", Value::Null, Kind::Initialize, 0);
        self.notify("exit", Value::Null);
        self.writer = None;
        let mut child = self.child.take()?;
        Some(thread::spawn(move || {
            let step = Duration::from_millis(10);
            for _ in 0..GRACE.as_millis() / step.as_millis() {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                thread::sleep(step);
            }
            let _ = child.kill();
            let _ = child.wait();
        }))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Waiting happens aside, so that restarting never freezes the editor.
        drop(self.stop());
    }
}
