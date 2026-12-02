//! Claude through its HTTP API, spoken by the system's `curl`.
use super::context::Prompt;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const URL: &str = "https://api.anthropic.com/v1/messages";
const VERSION: &str = "2026-10-21";
/// A suggestion is a line or a few: no need for more.
const MAX_TOKENS: u32 = 256;
/// Seconds before giving up.
const TIMEOUT: &str = "20";

const SYSTEM: &str = "You are the autocomplete engine of a code editor. The user message holds \
the text before and after the cursor of a file. Reply with only the text to insert at the \
cursor: no explanation, no code fences, no repetition of the text around it. Prefer short \
completions: finish the current line, or at most a few lines when the intent is clear. \
Match the style and indentation of the file. If there is nothing useful to add, reply with \
nothing.";

/// The JSON body of a request. Thinking and effort are set only where the
/// model takes them: other values would be refused.
pub fn request_body(prompt: &Prompt, model: &str) -> String {
    let user = format!(
        "File: {} ({})\n\n<before_cursor>{}</before_cursor>\n<after_cursor>{}</after_cursor>",
        prompt.name, prompt.language, prompt.before, prompt.after
    );
    let mut body = json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "system": SYSTEM,
        "messages": [{"role": "user", "content": user}],
    });
    let fast =
        ["claude-haiku-5", "claude-sonnet-5", "claude-opus-5", "claude-fable", "claude-mythos"];
    if fast.iter().any(|f| model.starts_with(f)) {
        body["output_config"] = json!({"effort": "low"});
    }
    // Only this family lets thinking be switched off.
    if model.starts_with("claude-haiku-5") {
        body["thinking"] = json!({"type": "disabled"});
    }
    body.to_string()
}

/// The text of an answer, or the reason the API gave for refusing.
pub fn parse_response(text: &str) -> Result<String, String> {
    let answer: Value = serde_json::from_str(text).map_err(|_| {
        let head: String = text.chars().take(80).collect();
        format!("réponse illisible : {head}")
    })?;
    if answer["type"] == "error" {
        let message = answer["error"]["message"].as_str().unwrap_or("erreur de l'API");
        return Err(message.to_string());
    }
    let blocks = answer["content"].as_array().map_or(&[][..], Vec::as_slice);
    Ok(blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x0b' => out.push_str("\\v"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What `curl -K -` reads: the key and the code travel through a pipe, never
/// through the arguments that other users of the machine can list.
pub fn curl_config(url: &str, key: &str, body: &str) -> String {
    let header = |h: String| format!("header = {}\n", quoted(&h));
    format!(
        "url = {}\nrequest = \"POST\"\n{}{}{}data-binary = {}\n",
        quoted(url),
        header("content-type: application/json".into()),
        header(format!("anthropic-version: {VERSION}")),
        header(format!("x-api-key: {key}")),
        quoted(body)
    )
}

/// Asks the API at `url`. Blocks until the answer or the timeout.
pub fn complete_at(url: &str, key: &str, prompt: &Prompt, model: &str) -> Result<String, String> {
    let config = curl_config(url, key, &request_body(prompt, model));
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", TIMEOUT, "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl est introuvable : {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.stdout.is_empty() {
        let error = String::from_utf8_lossy(&output.stderr);
        let reason = error.lines().next().unwrap_or("pas de réponse");
        return Err(reason.trim().to_string());
    }
    parse_response(&String::from_utf8_lossy(&output.stdout))
}

/// Asks Claude, with the key found in `ANTHROPIC_API_KEY`.
pub fn complete(prompt: &Prompt, model: &str) -> Result<String, String> {
    let key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_default();
    if key.trim().is_empty() {
        return Err("ANTHROPIC_API_KEY n'est pas définie".into());
    }
    complete_at(URL, key.trim(), prompt, model)
}
