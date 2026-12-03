//! The parts of the server's answers that the editor uses.
use super::position::Position;
use super::uri::uri_to_path;
use serde_json::Value;
use std::path::PathBuf;

pub struct Diagnostic {
    pub start: Position,
    pub end: Position,
    /// 1 error, 2 warning, 3 information, 4 hint.
    pub severity: u8,
    pub message: String,
    /// Given back to the server when asking for fixes.
    pub raw: Value,
}

#[derive(Clone)]
pub struct TextChange {
    pub start: Position,
    pub end: Position,
    pub text: String,
}

pub struct CompletionItem {
    pub label: String,
    pub kind: u8,
    pub detail: String,
    pub sort: String,
    /// What the typed prefix is compared with.
    pub filter: String,
    /// Where the replaced text starts, if the server says.
    pub start: Option<Position>,
    pub text: String,
    /// Edits elsewhere, such as an import.
    pub extra: Vec<TextChange>,
    /// Sent back to ask for the details.
    pub raw: Value,
}

#[derive(Clone)]
pub struct Location {
    pub path: PathBuf,
    pub position: Position,
}

/// Changes per file, or why they cannot be applied.
pub type WorkspaceEdit = Result<Vec<(PathBuf, Vec<TextChange>)>, String>;

fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(str::to_string)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn position(value: &Value) -> Option<Position> {
    let number = |key: &str| value[key].as_u64().map(|n| n as usize);
    Some(Position { line: number("line")?, character: number("character")? })
}

pub fn diagnostics(values: &Value) -> Vec<Diagnostic> {
    list(values)
        .iter()
        .filter_map(|d| {
            Some(Diagnostic {
                start: position(&d["range"]["start"])?,
                end: position(&d["range"]["end"])?,
                severity: d["severity"].as_u64().unwrap_or(1).clamp(1, 4) as u8,
                message: text(d, "message")?,
                raw: d.clone(),
            })
        })
        .collect()
}

pub fn changes(values: &Value) -> Vec<TextChange> {
    list(values)
        .iter()
        .filter_map(|c| {
            Some(TextChange {
                start: position(&c["range"]["start"])?,
                end: position(&c["range"]["end"])?,
                text: text(c, "newText")?,
            })
        })
        .collect()
}

fn completion_item(item: &Value) -> Option<CompletionItem> {
    let label = text(item, "label")?;
    let shown = label.trim().to_string();
    let edit = &item["textEdit"];
    // An edit has either a `range`, or an `insert` and a `replace` range.
    let range = if edit["range"].is_object() { &edit["range"] } else { &edit["insert"] };
    let inserted = text(edit, "newText").or_else(|| text(item, "insertText"));
    Some(CompletionItem {
        kind: item["kind"].as_u64().unwrap_or(1) as u8,
        detail: text(item, "detail")
            .or_else(|| text(&item["labelDetails"], "description"))
            .unwrap_or_default(),
        sort: text(item, "sortText").unwrap_or_else(|| shown.clone()),
        filter: text(item, "filterText").unwrap_or_else(|| shown.clone()),
        start: position(&range["start"]),
        text: inserted.unwrap_or_else(|| shown.clone()),
        extra: changes(&item["additionalTextEdits"]),
        raw: item.clone(),
        label: shown,
    })
}

/// The items, and whether typing more should ask again.
pub fn completion(result: &Value) -> (Vec<CompletionItem>, bool) {
    let (items, incomplete) = match result.is_array() {
        true => (result, false),
        false => (&result["items"], result["isIncomplete"].as_bool().unwrap_or(false)),
    };
    (list(items).iter().filter_map(completion_item).collect(), incomplete)
}

/// A location, a list of them, or a list of links.
pub fn locations(result: &Value) -> Vec<Location> {
    let values = match result.is_object() {
        true => std::slice::from_ref(result),
        false => list(result),
    };
    values
        .iter()
        .filter_map(|l| {
            let uri = l["uri"].as_str().or_else(|| l["targetUri"].as_str())?;
            let range = ["range", "targetSelectionRange"].iter().find(|k| l[**k].is_object())?;
            Some(Location { path: uri_to_path(uri)?, position: position(&l[*range]["start"])? })
        })
        .collect()
}

pub fn workspace_edit(result: &Value) -> WorkspaceEdit {
    let file = |uri: &str, edits: &Value| {
        let path = uri_to_path(uri).ok_or_else(|| format!("adresse inconnue : {uri}"))?;
        let changes = changes(edits);
        match changes.len() == list(edits).len() {
            true => Ok((path, changes)),
            false => Err("modification illisible".to_string()),
        }
    };
    if let Some(documents) = result["documentChanges"].as_array() {
        return documents
            .iter()
            .map(|d| match d["textDocument"]["uri"].as_str() {
                Some(uri) if d["kind"].is_null() => file(uri, &d["edits"]),
                _ => Err("créer ou renommer des fichiers n'est pas pris en charge".into()),
            })
            .collect();
    }
    let changes = result["changes"].as_object();
    changes.into_iter().flatten().map(|(uri, edits)| file(uri, edits)).collect()
}
