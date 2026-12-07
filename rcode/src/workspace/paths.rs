//! The form paths are compared and shown in.
use std::path::{Path, PathBuf};

/// A comparable form of a path, whether or not it exists.
pub fn identity(path: &Path) -> PathBuf {
    let full = path
        .canonicalize()
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf());
    match cfg!(windows) {
        true => without_verbatim(full),
        false => full,
    }
}

/// Windows gives canonical paths a `\\?\` prefix that `cmd.exe` refuses and
/// that never matches the same path coming from a language server.
pub fn without_verbatim(path: PathBuf) -> PathBuf {
    let Some(rest) = path.to_str().and_then(|t| t.strip_prefix(r"\\?\")) else { return path };
    if let Some(share) = rest.strip_prefix(r"UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match rest.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => PathBuf::from(rest),
        _ => path,
    }
}

/// A path as listed to the user: `/` between folders on every system.
pub fn slashed(path: &Path) -> String {
    let text = path.display().to_string();
    match cfg!(windows) {
        true => text.replace('\\', "/"),
        false => text,
    }
}
