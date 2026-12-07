//! The themes that can be installed: those shipped with the program, and newer
//! ones published in the repository. A theme is colours only, never code.
mod bundled;

use crate::theme::Theme;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const REPOSITORY: &str = "https://raw.githubusercontent.com/erdemm1020/rcode/main/TUICode/market";
pub const INDEX: &str = "index.toml";
/// Largest file accepted from the network.
const LIMIT: usize = 256 * 1024;
/// Most themes an index may list.
const MOST: usize = 500;

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Also the name of the file.
    pub name: String,
    pub title: String,
    pub dark: bool,
    /// Whose colour scheme it follows.
    pub after: String,
    pub licence: String,
}

#[derive(Deserialize)]
struct Index {
    #[serde(default)]
    theme: Vec<Entry>,
}

/// Gives the text of a file of the online market.
pub type Source = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// Names become file names: nothing that could leave the folder.
pub fn valid_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !name.is_empty() && name.len() <= 40 && !name.starts_with('-') && name.chars().all(plain)
}

/// Entries with a name that cannot be used are left out.
pub fn parse_index(text: &str) -> Result<Vec<Entry>, String> {
    if text.len() > LIMIT {
        return Err("catalogue trop gros".into());
    }
    let index: Index = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let mut entries = index.theme;
    entries.retain(|e| valid_name(&e.name));
    entries.truncate(MOST);
    Ok(entries)
}

/// The themes shipped with the program.
pub fn catalogue() -> Vec<Entry> {
    // Checked by the tests.
    parse_index(include_str!("../../market/index.toml")).unwrap_or_default()
}

pub fn bundled(name: &str) -> Option<&'static str> {
    bundled::THEMES.iter().find(|t| t.0 == name).map(|t| t.1)
}

pub fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.toml"))
}

/// Writes a theme into the user's folder, once it is known to be readable. A
/// file already there is the user's: it is kept.
pub fn install(folder: &Path, name: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    if !valid_name(name) {
        return Err("nom de thème invalide".into());
    }
    if text.len() > LIMIT {
        return Err("thème trop gros".into());
    }
    Theme::from_text(text)?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    match std::fs::File::create_new(file(folder, name)) {
        Ok(mut created) => created.write_all(text.as_bytes()).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn download(name: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "20", "--max-filesize"])
        .arg(LIMIT.to_string())
        .arg(format!("{REPOSITORY}/{name}"))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("curl introuvable : {e}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("téléchargement impossible : {reason}"));
    }
    String::from_utf8(output.stdout).map_err(|_| "réponse illisible".into())
}

/// The market published in the repository, read with the system's `curl`.
pub fn online() -> Source {
    Arc::new(download)
}
