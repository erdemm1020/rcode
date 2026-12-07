//! The folder tree, read one level at a time.
use super::identity;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Never listed.
const IGNORED: &[&str] = &[".git", ".DS_Store"];

fn changed(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder).and_then(|m| m.modified()).ok()
}

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

pub struct Explorer {
    root: PathBuf,
    /// Visible rows; the first one is the root.
    rows: Vec<Entry>,
    expanded: HashSet<PathBuf>,
    selected: usize,
    /// First visible row.
    pub top: usize,
    show_hidden: bool,
    /// When each open folder was last changed, as of the last reading.
    seen: Vec<(PathBuf, Option<SystemTime>)>,
}

impl Explorer {
    pub fn new(root: &Path, show_hidden: bool) -> Self {
        let root = identity(root);
        let expanded = HashSet::from([root.clone()]);
        let mut explorer = Self {
            root,
            rows: Vec::new(),
            expanded,
            selected: 0,
            top: 0,
            show_hidden,
            seen: Vec::new(),
        };
        explorer.refresh();
        explorer
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn rows(&self) -> &[Entry] {
        &self.rows
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn selected(&self) -> &Entry {
        &self.rows[self.selected]
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.rows.len() - 1);
    }

    pub fn move_by(&mut self, delta: isize) {
        self.select(self.selected.saturating_add_signed(delta));
    }

    /// Reads the open folders again, keeping the selected path if it still exists.
    pub fn refresh(&mut self) {
        let keep = self.rows.get(self.selected).map(|e| e.path.clone());
        let name = self
            .root
            .file_name()
            .map_or_else(|| self.root.display().to_string(), |n| n.to_string_lossy().into_owned());
        let root = Entry { path: self.root.clone(), name, depth: 0, is_dir: true, expanded: true };
        let mut rows = vec![root];
        self.list(&self.root, 1, &mut rows);
        self.rows = rows;
        let folders = self.rows.iter().filter(|e| e.expanded);
        self.seen = folders.map(|e| (e.path.clone(), changed(&e.path))).collect();
        let found = keep.and_then(|path| self.rows.iter().position(|e| e.path == path));
        self.select(found.unwrap_or(self.selected));
    }

    /// True when an open folder gained or lost entries since it was read.
    pub fn is_stale(&self) -> bool {
        self.seen.iter().any(|(path, time)| changed(path) != *time)
    }

    /// Appends the content of `dir`; an unreadable folder looks empty.
    fn list(&self, dir: &Path, depth: usize, rows: &mut Vec<Entry>) {
        let Ok(read) = fs::read_dir(dir) else { return };
        let mut entries: Vec<(bool, String, PathBuf)> = read
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let hidden = !self.show_hidden && name.starts_with('.');
                if hidden || IGNORED.contains(&name.as_str()) {
                    return None;
                }
                let path = e.path();
                Some((path.is_dir(), name, path))
            })
            .collect();
        entries
            .sort_by_cached_key(|(is_dir, name, _)| (!is_dir, name.to_lowercase(), name.clone()));
        for (is_dir, name, path) in entries {
            let expanded = is_dir && self.expanded.contains(&path);
            rows.push(Entry { path: path.clone(), name, depth, is_dir, expanded });
            if expanded {
                self.list(&path, depth + 1, rows);
            }
        }
    }

    /// Opens the selected folder.
    pub fn expand(&mut self) {
        let entry = self.selected();
        if entry.is_dir && !entry.expanded {
            self.expanded.insert(entry.path.clone());
            self.refresh();
        }
    }

    /// Closes the selected folder, or goes to the parent folder.
    pub fn collapse(&mut self) {
        if self.selected == 0 {
            return;
        }
        let entry = self.selected();
        if entry.expanded {
            self.expanded.remove(&entry.path.clone());
            return self.refresh();
        }
        let depth = entry.depth;
        let parent = self.rows[..self.selected].iter().rposition(|e| e.depth < depth);
        self.select(parent.unwrap_or(0));
    }

    /// Folders open or close; a file is returned to be opened.
    pub fn toggle(&mut self) -> Option<PathBuf> {
        let entry = self.selected();
        if !entry.is_dir {
            return Some(entry.path.clone());
        }
        match entry.expanded {
            true if self.selected > 0 => self.collapse(),
            _ => self.expand(),
        }
        None
    }

    pub fn toggle_hidden(&mut self) {
        self.set_hidden(!self.show_hidden);
    }

    pub fn set_hidden(&mut self, show: bool) {
        self.show_hidden = show;
        self.refresh();
    }

    /// Selects `path`, opening its parent folders. False if it is not listed.
    pub fn reveal(&mut self, path: &Path) -> bool {
        let path = identity(path);
        if !path.starts_with(&self.root) {
            return false;
        }
        let parents = path.ancestors().skip(1).take_while(|p| p.starts_with(&self.root));
        self.expanded.extend(parents.map(Path::to_path_buf));
        self.refresh();
        let found = self.rows.iter().position(|e| e.path == path);
        self.select(found.unwrap_or(self.selected));
        found.is_some()
    }

    /// Where a new entry goes: the selected folder, or the selected file's folder.
    pub fn target_dir(&self) -> PathBuf {
        let entry = self.selected();
        match (entry.is_dir, entry.path.parent()) {
            (false, Some(parent)) => parent.to_path_buf(),
            _ => entry.path.clone(),
        }
    }
}
