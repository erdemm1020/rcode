//! File management. Nothing here ever overwrites an existing entry.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn exists_error() -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, "existe déjà")
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Joins what the user typed to `base`.
fn target(base: &Path, input: &str) -> io::Result<PathBuf> {
    if input.trim().is_empty() {
        return Err(invalid("nom vide"));
    }
    Ok(base.join(input))
}

pub fn create_file(base: &Path, input: &str) -> io::Result<PathBuf> {
    let path = target(base, input)?;
    if input.ends_with(std::path::is_separator) || path.file_name().is_none() {
        return Err(invalid("nom de fichier invalide"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => exists_error(),
        _ => e,
    })?;
    Ok(path)
}

pub fn create_dir(base: &Path, input: &str) -> io::Result<PathBuf> {
    let path = target(base, input)?;
    if exists(&path) {
        return Err(exists_error());
    }
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// True when both names designate one entry, as on case-insensitive systems.
fn only_case_differs(a: &Path, b: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    lower(a) == lower(b) && same_entry(a, b)
}

#[cfg(unix)]
fn same_entry(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |p: &Path| p.symlink_metadata().ok().map(|m| (m.dev(), m.ino()));
    id(a) == id(b)
}

/// Without file numbers, the names alone decide.
#[cfg(not(unix))]
fn same_entry(_: &Path, _: &Path) -> bool {
    true
}

/// Renames or moves `from`; `input` is relative to its folder.
pub fn rename(from: &Path, input: &str) -> io::Result<PathBuf> {
    let parent = from.parent().ok_or_else(|| invalid("impossible de renommer la racine"))?;
    let to = target(parent, input)?;
    if to == from {
        return Ok(to);
    }
    if exists(&to) && !only_case_differs(from, &to) {
        return Err(exists_error());
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(from, &to)?;
    Ok(to)
}

/// Deletes for good. Links are removed, never followed.
pub fn delete(path: &Path) -> io::Result<()> {
    match path.symlink_metadata()?.is_dir() {
        true => fs::remove_dir_all(path),
        false => fs::remove_file(path),
    }
}
