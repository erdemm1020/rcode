//! Parsing the answers about information, and the fixes a server proposes.
use super::protocol::{self, WorkspaceEdit};
use serde_json::Value;

/// Longest piece of information kept, in lines.
const LINES: usize = 60;
/// Most fixes listed.
const ACTIONS: usize = 40;

/// A line of information, and whether it is code.
pub type Said = (bool, String);

fn plain(line: &str) -> String {
    // The usual marks of Markdown, which a terminal would show as they are.
    let line = line.trim_start_matches('#').trim_start();
    line.replace("**", "").replace("\\_", "_").replace('`', "")
}

fn markdown(text: &str, out: &mut Vec<Said>) {
    let mut code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
        } else if code {
            out.push((true, line.to_string()));
        } else if !matches!(line.trim(), "---" | "___" | "***") {
            let line = plain(line);
            // One empty line is enough between two parts.
            if !line.trim().is_empty() || out.last().is_some_and(|l| !l.1.trim().is_empty()) {
                out.push((false, line));
            }
        }
    }
}

fn contents(value: &Value, out: &mut Vec<Said>) {
    match value {
        Value::String(text) => markdown(text, out),
        Value::Array(parts) => parts.iter().for_each(|p| contents(p, out)),
        Value::Object(_) => {
            let Some(text) = value["value"].as_str() else { return };
            match value["language"].is_string() {
                true => out.extend(text.lines().map(|l| (true, l.to_string()))),
                false => markdown(text, out),
            }
        }
        _ => {}
    }
}

/// The lines of a `textDocument/hover` answer.
pub fn hover(result: &Value) -> Vec<Said> {
    let mut out = Vec::new();
    contents(&result["contents"], &mut out);
    out.truncate(LINES);
    while out.last().is_some_and(|l| l.1.trim().is_empty()) {
        out.pop();
    }
    out
}

/// A change a server proposes.
pub struct CodeAction {
    pub title: String,
    pub edit: Option<WorkspaceEdit>,
    /// Run by the server afterwards: `{command, arguments}`.
    pub command: Option<Value>,
}

/// The answer of `textDocument/codeAction`: actions and bare commands.
pub fn code_actions(result: &Value) -> Vec<CodeAction> {
    let list = result.as_array().map_or(&[][..], Vec::as_slice);
    list.iter()
        .filter(|a| !a["disabled"].is_object())
        .filter_map(|a| {
            let title = a["title"].as_str()?.to_string();
            let edit = a["edit"].is_object().then(|| protocol::workspace_edit(&a["edit"]));
            let command = match &a["command"] {
                // A bare command: its name sits where an action has an object.
                Value::String(_) => Some(a.clone()),
                Value::Object(_) => Some(a["command"].clone()),
                _ => None,
            };
            (edit.is_some() || command.is_some()).then_some(CodeAction { title, edit, command })
        })
        .take(ACTIONS)
        .collect()
}
