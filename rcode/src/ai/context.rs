//! What is sent to the model, what is never sent, and how the answer is tidied.
use ropey::Rope;
use std::path::Path;

/// Characters read before and after the cursor.
const BEFORE: usize = 6000;
const AFTER: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub name: String,
    pub language: String,
    pub before: String,
    pub after: String,
}

/// The text around the cursor, cut at line boundaries when it is long.
pub fn build(rope: &Rope, cursor: usize, name: &str, language: &str) -> Prompt {
    let cursor = cursor.min(rope.len_chars());
    let mut from = cursor.saturating_sub(BEFORE);
    if from > 0 {
        let line = rope.char_to_line(from);
        // Starting at the next line, unless the cursor's line is the one cut.
        if rope.line_to_char(line) != from && line + 1 < rope.len_lines() {
            let next = rope.line_to_char(line + 1);
            if next <= cursor {
                from = next;
            }
        }
    }
    let mut to = (cursor + AFTER).min(rope.len_chars());
    if to < rope.len_chars() {
        let start = rope.line_to_char(rope.char_to_line(to));
        if start > cursor {
            to = start;
        }
    }
    Prompt {
        name: name.to_string(),
        language: language.to_string(),
        before: rope.slice(from..cursor).to_string(),
        after: rope.slice(cursor..to).to_string(),
    }
}

/// False for files that usually hold secrets: they are never sent.
pub fn allowed(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let folders = ["ssh", "aws", "gnupg"];
    let hidden_folder = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .any(|c| folders.iter().any(|f| c.as_os_str().to_string_lossy() == format!(".{f}")));
    let keys = [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore"];
    let prefixes = [".env", "id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"];
    let words = ["secret", "credential", "password", "passwd"];
    let exact = [".netrc", ".npmrc", ".pypirc", ".git-credentials"];
    !(hidden_folder
        || keys.iter().any(|k| name.ends_with(k))
        || prefixes.iter().any(|p| name.starts_with(p))
        || words.iter().any(|w| name.contains(w))
        || exact.contains(&name.as_str()))
}

/// Removes what a model adds around the text: code fences, trailing blanks,
/// and a last line that the file already has.
pub fn clean(raw: String, after: &str) -> String {
    let mut lines: Vec<&str> = raw.lines().collect();
    if lines.first().is_some_and(|l| l.trim_start().starts_with("```")) {
        lines.remove(0);
    }
    if lines.last().is_some_and(|l| l.trim() == "```") {
        lines.pop();
    }
    let mut text = lines.join("\n");
    if raw.starts_with('\n') && !text.starts_with('\n') {
        text.insert(0, '\n');
    }
    let text = text.trim_end();
    let next = after.lines().map(str::trim).find(|l| !l.is_empty());
    let mut kept: Vec<&str> = text.lines().collect();
    if kept.len() > 1
        && let Some(next) = next
        && kept.last().is_some_and(|l| l.trim() == next)
    {
        kept.pop();
    }
    let text = kept.join("\n");
    let text = text.trim_end();
    if text.trim().is_empty() { String::new() } else { text.to_string() }
}
