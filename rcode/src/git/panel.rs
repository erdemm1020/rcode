//! The changes shown in the Git window, and what is done with them. Unlike the
//! other questions, indexing and committing are asked by the user: the hooks of
//! the repository run as they would from a terminal.
use super::repo::{git, read};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A file in one of the two lists.
#[derive(Clone, Debug)]
pub struct ChangeRow {
    /// Relative to the top of the repository.
    pub path: String,
    /// Its former name, for a rename.
    pub from: Option<String>,
    pub staged: bool,
    /// `M`, `A`, `D`, `R`, `U` (conflict) or `?` (new to Git).
    pub code: char,
}

/// Rows of `status --porcelain=v1 -z`: indexed ones first.
pub fn parse_changes(text: &str) -> Vec<ChangeRow> {
    let (mut staged, mut waiting) = (Vec::new(), Vec::new());
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
        let mut letters = code.chars();
        let (index, tree) = (letters.next().unwrap_or(' '), letters.next().unwrap_or(' '));
        let from = code.contains(['R', 'C']).then(|| entries.next()).flatten();
        let row = |staged, code| ChangeRow {
            path: path.to_string(),
            from: from.map(str::to_string),
            staged,
            code,
        };
        match code {
            "??" => waiting.push(row(false, '?')),
            "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD" => waiting.push(row(false, 'U')),
            _ => {
                if index != ' ' {
                    staged.push(row(true, index));
                }
                if tree != ' ' {
                    waiting.push(row(false, tree));
                }
            }
        }
    }
    staged.extend(waiting);
    staged
}

/// The top of the repository containing `dir`, and its changes.
pub fn changes(dir: &Path) -> Result<(PathBuf, Vec<ChangeRow>), String> {
    let top = read(dir, &["rev-parse", "--show-toplevel"]).ok_or("pas de dépôt Git ici")?;
    let top = PathBuf::from(top.trim_end_matches(['\r', '\n']));
    let args = ["status", "--porcelain=v1", "-z", "--untracked-files=all"];
    let text = read(&top, &args).ok_or("git status a échoué")?;
    Ok((top, parse_changes(&text)))
}

fn failure(output: &std::process::Output) -> String {
    let said = String::from_utf8_lossy(&output.stderr);
    let said = if said.trim().is_empty() { String::from_utf8_lossy(&output.stdout) } else { said };
    let useful = said.lines().filter(|l| !l.trim().is_empty());
    let useful: Vec<&str> = useful.filter(|l| !l.starts_with("hint:")).collect();
    useful.last().map_or("git a échoué", |l| l.trim()).to_string()
}

/// Runs a command that must succeed. File names are taken literally.
fn act(top: &Path, args: &[&str], paths: &[&str]) -> Result<(), String> {
    let mut all = vec!["--literal-pathspecs"];
    all.extend(args);
    all.push("--");
    all.extend(paths);
    let output = git(top, &all).ok_or("git introuvable")?;
    output.status.success().then_some(()).ok_or_else(|| failure(&output))
}

/// Adds files to the index, or takes them out of it.
pub fn stage(top: &Path, rows: &[ChangeRow], into: bool) -> Result<(), String> {
    let paths: Vec<&str> = rows
        .iter()
        .flat_map(|r| [Some(&r.path), r.from.as_ref()])
        .flatten()
        .map(String::as_str)
        .collect();
    if paths.is_empty() {
        return Ok(());
    }
    if into {
        // A former name no longer exists: only the present one is added.
        let present: Vec<&str> = rows.iter().map(|r| r.path.as_str()).collect();
        return act(top, &["add", "-A"], &present);
    }
    match read(top, &["rev-parse", "-q", "--verify", "HEAD"]) {
        Some(_) => act(top, &["reset", "-q"], &paths),
        // Before the first commit there is nothing to go back to.
        None => act(top, &["rm", "-r", "-q", "-f", "--cached"], &paths),
    }
}

/// Commits the index. The message goes through standard input. Returns the line
/// naming the new commit.
pub fn commit(top: &Path, message: &str) -> Result<String, String> {
    let mut child = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(top)
        .args(["commit", "--cleanup=strip", "-F", "-"])
        .env("GIT_TERMINAL_PROMPT", "0")
        // A passphrase asked in the terminal would draw over the editor.
        .env_remove("GPG_TTY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git introuvable : {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        // A failure shows in the result of the command.
        let _ = input.write_all(message.as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(failure(&output));
    }
    let said = String::from_utf8_lossy(&output.stdout);
    Ok(said.lines().next().unwrap_or("").to_string())
}

/// What a row changes, as a diff.
pub fn difference(top: &Path, row: &ChangeRow) -> Result<String, String> {
    let mut args = vec!["--literal-pathspecs", "diff", "--no-color", "--no-ext-diff"];
    args.push("--no-textconv");
    if row.staged {
        args.push("--cached");
    }
    args.push("--");
    args.push(&row.path);
    args.extend(row.from.as_deref());
    let output = git(top, &args).ok_or("git introuvable")?;
    if !output.status.success() {
        return Err(failure(&output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
