//! Loading and atomic saving.
use super::Document;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const BOM: &str = "\u{feff}";

/// Identifies a file version on disk.
#[derive(Clone, Copy, PartialEq)]
pub struct Stamp(Option<SystemTime>, u64);

/// A file emptied this recently is probably being rewritten.
const SETTLING: Duration = Duration::from_millis(300);

fn stamp(path: &Path) -> Option<Stamp> {
    fs::metadata(path).ok().map(|m| Stamp(m.modified().ok(), m.len()))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

impl Document {
    /// Opens `path`; a missing file gives an empty document created on save.
    pub fn open(path: &Path) -> io::Result<Self> {
        let disk = stamp(path);
        let mut text = match fs::metadata(path) {
            Ok(m) if m.is_dir() => return Err(invalid("c'est un dossier")),
            Ok(m) if !m.is_file() => return Err(invalid("fichier spécial")),
            Ok(_) => {
                String::from_utf8(fs::read(path)?).map_err(|_| invalid("fichier non UTF-8"))?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let bom = text.starts_with(BOM);
        if bom {
            text.drain(..BOM.len());
        }
        let mut doc = Self::new(&text);
        (doc.path, doc.disk, doc.bom) = (Some(path.to_path_buf()), disk, bom);
        Ok(doc)
    }

    /// True when the file was modified, created or removed by someone else.
    pub fn changed_on_disk(&self) -> bool {
        self.path.as_deref().is_some_and(|p| stamp(p) != self.disk)
    }

    /// The version of the file now on disk; `None` when there is none.
    pub fn disk_stamp(&self) -> Option<Stamp> {
        self.path.as_deref().and_then(stamp)
    }

    /// Takes the content of the file, as an edit that can be undone. True when
    /// the text changed.
    pub fn reload(&mut self) -> io::Result<bool> {
        let path = self.path.clone().ok_or_else(|| invalid("aucun nom de fichier"))?;
        let metadata = fs::metadata(&path)?;
        if self.image {
            // Only note that there is something new to decode.
            self.disk = self.disk_stamp();
            self.revision += 1;
            return Ok(true);
        }
        let recent = metadata.modified().ok().and_then(|m| m.elapsed().ok());
        if metadata.len() == 0 && self.rope.len_chars() > 0 && recent.is_some_and(|a| a < SETTLING)
        {
            return Ok(false);
        }
        let fresh = Self::open(&path)?;
        let changed = self.rope != fresh.rope;
        if changed {
            self.adopt(&fresh.rope);
        }
        (self.disk, self.bom, self.line_ending) = (fresh.disk, fresh.bom, fresh.line_ending);
        self.mark_saved();
        Ok(changed)
    }

    pub fn save(&mut self) -> io::Result<()> {
        if self.image {
            return Err(invalid("une image ne s'enregistre pas"));
        }
        let path = self.path.clone().ok_or_else(|| invalid("aucun nom de fichier"))?;
        self.write_atomic(&resolve_link(&path))?;
        self.disk = stamp(&path);
        self.mark_saved();
        self.saves += 1;
        Ok(())
    }

    /// Saves under a new name; the old one is kept if writing fails.
    pub fn save_as(&mut self, path: &Path) -> io::Result<()> {
        let old = (self.path.replace(path.to_path_buf()), self.disk);
        let result = self.save();
        if result.is_err() {
            (self.path, self.disk) = old;
        }
        result
    }

    fn write_atomic(&self, target: &Path) -> io::Result<()> {
        let existing = fs::metadata(target).ok();
        if let Some(m) = &existing {
            if !m.is_file() {
                return Err(invalid("la cible n'est pas un fichier"));
            }
            if m.permissions().readonly() {
                return Err(invalid("fichier en lecture seule"));
            }
        }
        let name = target.file_name().ok_or_else(|| invalid("nom de fichier invalide"))?;
        let parent = match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent)?;
        let tmp =
            parent.join(format!(".{}.rcode-{}.tmp", name.to_string_lossy(), std::process::id()));

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if existing.is_some() {
            // Never expose a private file while it is being written.
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        let file = options.open(&tmp)?;
        let result = (|| {
            let mut out = BufWriter::new(&file);
            if self.bom {
                out.write_all(BOM.as_bytes())?;
            }
            for chunk in self.rope.chunks() {
                out.write_all(chunk.as_bytes())?;
            }
            out.flush()?;
            if let Some(m) = &existing {
                file.set_permissions(m.permissions())?;
            }
            file.sync_all()?;
            fs::rename(&tmp, target)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}

/// Follows symlinks (even dangling ones) so that saving keeps the link.
fn resolve_link(path: &Path) -> PathBuf {
    let mut path = path.to_path_buf();
    for _ in 0..32 {
        let Ok(next) = fs::read_link(&path) else { break };
        path = match path.parent() {
            Some(dir) => dir.join(next),
            None => next,
        };
    }
    path
}
