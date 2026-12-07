//! A language server living in a test thread. It keeps its own copy of the
//! documents, built only from what the editor sends.
use rcode::lsp::transport::{read_message, write_message};
use rcode::lsp::{Connection, Connector};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufReader, PipeWriter, pipe};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default)]
pub struct Log {
    /// URI -> text.
    pub documents: BTreeMap<String, String>,
    /// Methods received, in order; replies to server requests as "reply".
    pub methods: Vec<String>,
    pub started: usize,
}

#[derive(Clone, Default)]
pub struct Options {
    pub utf8: bool,
    /// Stop answering and close the connection on this method.
    pub die_on: Option<&'static str>,
    /// A file outside the editor, used by definition, references and rename.
    pub other: Option<PathBuf>,
    /// Do not answer this method until the editor sends the next message.
    pub delay: Option<&'static str>,
    /// Nothing has a definition.
    pub nowhere: bool,
    /// Asks for changes nobody asked it for.
    pub pushy: bool,
}

pub type Shared = Arc<Mutex<Log>>;

pub fn connector(options: Options) -> (Connector, Shared) {
    let log = Shared::default();
    let shared = log.clone();
    let connect: Connector = Box::new(move |_, _| {
        let (client_reads, server_writes) = pipe()?;
        let (server_reads, client_writes) = pipe()?;
        let (options, log) = (options.clone(), shared.clone());
        log.lock().unwrap().started += 1;
        thread::spawn(move || serve(BufReader::new(server_reads), server_writes, options, log));
        Ok(Connection::new(client_reads, client_writes))
    });
    (connect, log)
}

/// Byte offset of an LSP position.
fn offset(text: &str, position: &Value, utf8: bool) -> usize {
    let line = position["line"].as_u64().unwrap() as usize;
    let mut left = position["character"].as_u64().unwrap() as usize;
    let mut at: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    for c in text[at..].chars() {
        if left == 0 {
            break;
        }
        left -= if utf8 { c.len_utf8() } else { c.len_utf16() };
        at += c.len_utf8();
    }
    at
}

fn position(text: &str, byte: usize, utf8: bool) -> Value {
    let line = text[..byte].matches('\n').count();
    let start = text[..byte].rfind('\n').map_or(0, |i| i + 1);
    let before = &text[start..byte];
    let character = if utf8 { before.len() } else { before.encode_utf16().count() };
    json!({"line": line, "character": character})
}

fn range(text: &str, from: usize, to: usize, utf8: bool) -> Value {
    json!({"start": position(text, from, utf8), "end": position(text, to, utf8)})
}

/// The identifier around `byte`.
fn word(text: &str, byte: usize) -> (usize, usize) {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let before = text[..byte].char_indices().rfind(|&(_, c)| !part(c));
    let from = before.map_or(0, |(i, c)| i + c.len_utf8());
    let to = text[byte..].find(|c| !part(c)).map_or(text.len(), |i| byte + i);
    (from, to)
}

fn serve(
    mut input: BufReader<std::io::PipeReader>,
    mut output: PipeWriter,
    options: Options,
    log: Shared,
) {
    let utf8 = options.utf8;
    let mut delayed = None;
    while let Ok(Some(message)) = read_message(&mut input) {
        let method = message["method"].as_str().unwrap_or("reply").to_string();
        log.lock().unwrap().methods.push(method.clone());
        if options.die_on == Some(method.as_str()) {
            return;
        }
        if method != "reply"
            && let Some(late) = delayed.take()
        {
            write_message(&mut output, &late).unwrap();
        }
        let params = &message["params"];
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("").to_string();
        let mut documents = log.lock().unwrap().documents.clone();
        let mut send = |value: Value| write_message(&mut output, &value).unwrap();
        let mut all = documents.clone();
        if let Some(path) = &options.other {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            all.entry(rcode::lsp::uri::path_to_uri(path)).or_insert(text);
        }
        // Every occurrence of the word under the cursor.
        let occurrences = || -> Vec<(String, Value)> {
            let text = &documents[&uri];
            let (from, to) = word(text, offset(text, &params["position"], utf8));
            let name = &text[from..to];
            all.iter()
                .flat_map(|(uri, text)| {
                    text.match_indices(name)
                        .map(|(i, _)| (uri.clone(), range(text, i, i + name.len(), utf8)))
                })
                .collect()
        };
        let result = match method.as_str() {
            "initialize" => Some(json!({"capabilities": {
                "positionEncoding": if utf8 { "utf-8" } else { "utf-16" },
                "textDocumentSync": {"openClose": true, "change": 2, "save": {}},
                "completionProvider": {"triggerCharacters": ["."], "resolveProvider": true},
                "definitionProvider": true, "referencesProvider": true, "renameProvider": true,
                "hoverProvider": true, "documentFormattingProvider": true,
                "codeActionProvider": true,
                "executeCommandProvider": {"commands": ["fake.apply"]},
            }})),
            "initialized" => {
                send(json!({"jsonrpc": "2.0", "id": "cfg", "method": "workspace/configuration",
                    "params": {"items": [{}, {}]}}));
                None
            }
            "textDocument/didOpen" => {
                let text = params["textDocument"]["text"].as_str().unwrap().to_string();
                documents.insert(uri.clone(), text);
                send(diagnostics(&uri, &documents[&uri], utf8));
                if options.pushy {
                    send(apply_edit(&uri, "# uninvited\n"));
                }
                None
            }
            "textDocument/didChange" => {
                let text = documents.get_mut(&uri).expect("change before open");
                for change in params["contentChanges"].as_array().unwrap() {
                    let new = change["text"].as_str().unwrap();
                    match change.get("range") {
                        Some(r) => {
                            let from = offset(text, &r["start"], utf8);
                            let to = offset(text, &r["end"], utf8);
                            text.replace_range(from..to, new);
                        }
                        None => *text = new.to_string(),
                    }
                }
                send(diagnostics(&uri, &documents[&uri], utf8));
                None
            }
            "textDocument/didClose" => {
                documents.remove(&uri);
                None
            }
            "textDocument/completion" => {
                let text = &documents[&uri];
                let at = offset(text, &params["position"], utf8);
                let (from, _) = word(text, at);
                let items = ["print", "private", "zebra"].map(|label| {
                    json!({"label": label, "kind": 3, "detail": "fake",
                        "textEdit": {"range": range(text, from, at, utf8), "newText": label}})
                });
                Some(json!({"isIncomplete": false, "items": items}))
            }
            "completionItem/resolve" => {
                let mut item = params.clone();
                if item["label"] == "print" {
                    let top = json!({"line": 0, "character": 0});
                    item["additionalTextEdits"] = json!([
                        {"range": {"start": top, "end": top}, "newText": "import print\n"}]);
                }
                Some(item)
            }
            "textDocument/definition" if options.nowhere => Some(json!([])),
            "textDocument/definition" => {
                let path = options.other.as_ref().unwrap();
                let place = json!({"line": 1, "character": 4});
                Some(json!([{"uri": rcode::lsp::uri::path_to_uri(path),
                    "range": {"start": place, "end": place}}]))
            }
            "textDocument/references" => Some(Value::Array(
                occurrences()
                    .into_iter()
                    .map(|(uri, range)| json!({"uri": uri, "range": range}))
                    .collect(),
            )),
            "textDocument/rename" => {
                let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
                for (uri, range) in occurrences() {
                    let edit = json!({"range": range, "newText": params["newName"]});
                    changes.entry(uri).or_default().push(edit);
                }
                let changes: Vec<Value> = changes
                    .into_iter()
                    .map(|(uri, edits)| {
                        json!({"textDocument": {"uri": uri, "version": null},
                        "edits": edits})
                    })
                    .collect();
                Some(json!({"documentChanges": changes}))
            }
            "textDocument/hover" => {
                let text = &documents[&uri];
                let (from, to) = word(text, offset(text, &params["position"], utf8));
                let value = format!(
                    "```python\ndef {}() -> int\n```\n---\nRenvoie le **nom**.",
                    &text[from..to]
                );
                match from == to {
                    true => Some(Value::Null),
                    false => Some(json!({"contents": {"kind": "markdown", "value": value}})),
                }
            }
            // Doubled spaces become single ones.
            "textDocument/formatting" => {
                let text = &documents[&uri];
                let edits: Vec<Value> = text
                    .match_indices("  ")
                    .map(|(i, _)| json!({"range": range(text, i, i + 1, utf8), "newText": ""}))
                    .collect();
                Some(Value::Array(edits))
            }
            "textDocument/codeAction" if options.nowhere => Some(json!([])),
            "textDocument/codeAction" => {
                let top = json!({"line": 0, "character": 0});
                let edit = json!({"range": {"start": top, "end": top}, "newText": "# fixed\n"});
                let mut changes = serde_json::Map::new();
                changes.insert(uri.clone(), json!([edit]));
                Some(json!([
                    {"title": "Ajouter un en-tête", "kind": "quickfix",
                        "edit": {"changes": changes}},
                    {"title": "Lancer la commande", "command": "fake.apply",
                        "arguments": [uri]},
                ]))
            }
            "workspace/executeCommand" => {
                let target = params["arguments"][0].as_str().unwrap_or("");
                send(apply_edit(target, "# by command\n"));
                Some(Value::Null)
            }
            "shutdown" => Some(Value::Null),
            "exit" => return,
            _ => None,
        };
        log.lock().unwrap().documents = documents;
        if let (Some(result), Some(id)) = (result, message.get("id")) {
            let reply = json!({"jsonrpc": "2.0", "id": id, "result": result});
            match options.delay == Some(method.as_str()) {
                true => delayed = Some(reply),
                false => write_message(&mut output, &reply).unwrap(),
            }
        }
    }
}

/// A request of the server's: insert `text` at the top of a file.
fn apply_edit(uri: &str, text: &str) -> Value {
    let top = json!({"line": 0, "character": 0});
    let mut changes = serde_json::Map::new();
    changes
        .insert(uri.to_string(), json!([{"range": {"start": top, "end": top}, "newText": text}]));
    json!({"jsonrpc": "2.0", "id": "apply", "method": "workspace/applyEdit",
        "params": {"edit": {"changes": changes}}})
}

/// An error on every "BAD", a warning on every "WARN".
fn diagnostics(uri: &str, text: &str, utf8: bool) -> Value {
    let found: Vec<Value> = [("BAD", 1, "mauvais code"), ("WARN", 2, "attention")]
        .iter()
        .flat_map(|&(word, severity, message)| {
            text.match_indices(word).map(move |(i, _)| {
                json!({"range": range(text, i, i + word.len(), utf8), "severity": severity,
                    "message": message})
            })
        })
        .collect();
    json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
        "params": {"uri": uri, "diagnostics": found}})
}
