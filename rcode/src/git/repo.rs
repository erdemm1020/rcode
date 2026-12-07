//! Questions asked to the `git` command.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FileState {
    Modified,
    Added,
    Untracked,
    Deleted,
    Conflict,
}

pub struct Status {
    /// Top folder of the repository.
    pub root: PathBuf,
    pub branch: String,
    /// Commit checked out; empty before the first one.
    pub head: String,
    /// Changed files. A path ending with `/` is a whole untracked folder.
    pub files: HashMap<PathBuf, FileState>,
}

impl Status {
    pub fn state(&self, path: &Path) -> Option<FileState> {
        if let Some(&state) = self.files.get(path) {
            return Some(state);
        }
        let untracked = |p: &Path| self.files.get(p) == Some(&FileState::Untracked);
        let inside = path.ancestors().skip(1).take_while(|p| p.starts_with(&self.root));
        inside.into_iter().any(untracked).then_some(FileState::Untracked)
    }

    /// True for a folder holding changed files.
    pub fn contains_changes(&self, folder: &Path) -> bool {
        self.files.keys().any(|p| p.starts_with(folder))
    }
}

/// Runs git in `dir`. Nothing the repository configures may start a program
/// on its own, and no lock is taken that would disturb the user's commands.
pub(super) fn git(dir: &Path, args: &[&str]) -> Option<Output> {
    Command::new("git")
        .arg("--no-optional-locks")
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()
}

/// The output of a successful command.
pub(super) fn read(dir: &Path, args: &[&str]) -> Option<String> {
    let output = git(dir, args).filter(|o| o.status.success())?;
    String::from_utf8(output.stdout).ok()
}

/// Branch and changed files of `status --porcelain -z --branch`.
pub fn parse_status(text: &str) -> (String, Vec<(String, FileState)>) {
    let (mut branch, mut files) = (String::new(), Vec::new());
    let mut entries = text.split('\0');
    while let Some(entry) = entries.next() {
        if let Some(header) = entry.strip_prefix("## ") {
            let name = header
                .strip_prefix("No commits yet on ")
                .unwrap_or_else(|| header.split("...").next().unwrap_or(header));
            branch = match name {
                "HEAD (no branch)" => "HEAD détachée".into(),
                name => name.into(),
            };
            continue;
        }
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
        // A renamed or copied file is followed by its former name.
        if code.contains(['R', 'C']) {
            entries.next();
        }
        let state = match code {
            "??" => FileState::Untracked,
            "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD" => FileState::Conflict,
            c if c.contains('D') => FileState::Deleted,
            c if c.starts_with('A') => FileState::Added,
            _ => FileState::Modified,
        };
        files.push((path.to_string(), state));
    }
    (branch, files)
}

/// `None` outside a repository or without git.
pub fn status(dir: &Path) -> Option<Status> {
    let top = read(dir, &["rev-parse", "--show-toplevel"])?;
    let root = crate::workspace::identity(Path::new(top.trim_end_matches(['\r', '\n'])));
    let head = read(dir, &["rev-parse", "-q", "--verify", "HEAD"]).unwrap_or_default();
    let args = ["status", "--porcelain=v1", "-z", "--branch", "--untracked-files=normal"];
    let (branch, files) = parse_status(&read(dir, &args)?);
    // Joined part by part: a trailing slash would disturb comparisons.
    let join = |p: String| root.join(p.trim_end_matches('/'));
    let files = files.into_iter().map(|(p, s)| (join(p), s)).collect();
    Some(Status { head: head.trim().to_string(), branch, files, root })
}

/// The committed text of a file, to compare with: empty for a new file, `None`
/// when there is nothing to show (no repository, ignored, not text).
pub fn base_content(file: &Path) -> Option<String> {
    let dir = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let name = file.file_name()?.to_str()?;
    let committed = git(dir, &["show", &format!("HEAD:./{name}")])?;
    if committed.status.success() {
        return String::from_utf8(committed.stdout).ok();
    }
    read(dir, &["rev-parse", "--is-inside-work-tree"]).filter(|a| a.trim() == "true")?;
    let ignored = git(dir, &["check-ignore", "-q", "--", name])?.status.success();
    (!ignored).then(String::new)
}

/// Every uncommitted change of the repository containing `dir`.
pub fn project_diff(dir: &Path) -> Result<String, String> {
    let common = ["diff", "--no-color", "--no-ext-diff", "--no-textconv"];
    // Before the first commit, only staged files can be compared.
    let target = match read(dir, &["rev-parse", "-q", "--verify", "HEAD"]) {
        Some(_) => "HEAD",
        None => "--cached",
    };
    let mut args = common.to_vec();
    args.push(target);
    let output = git(dir, &args).ok_or("git introuvable")?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(error.lines().next().unwrap_or("git a échoué").to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
