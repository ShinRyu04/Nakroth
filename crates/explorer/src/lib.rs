use anyhow::{bail, Context, Result};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use ui::fluxicon_for_path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryActivityDot {
    None,
    GitModified, // Hellfire Amber #f59e0b
    GitUntracked, // Emerald #10b981
    AgentEditing, // Abyssal Crimson #ff1f4b
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTreeRow {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub is_expanded: bool,
    pub is_ignored: bool,
    pub icon_asset: String,
    pub activity_dot: EntryActivityDot,
}

pub struct ExplorerTree {
    pub root: PathBuf,
    pub expanded_dirs: HashSet<PathBuf>,
    pub selected_paths: HashSet<PathBuf>,
    pub status_dots: HashMap<PathBuf, EntryActivityDot>,
    pub changed_only_filter: bool,
    rows: Vec<FileTreeRow>,
}

const DEFAULT_IGNORED_NAMES: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "__pycache__",
];

impl ExplorerTree {
    pub fn new(root: PathBuf) -> Self {
        let mut expanded_dirs = HashSet::new();
        expanded_dirs.insert(root.clone());
        let mut tree = Self {
            root,
            expanded_dirs,
            selected_paths: HashSet::new(),
            status_dots: HashMap::new(),
            changed_only_filter: false,
            rows: Vec::new(),
        };
        let _ = tree.refresh();
        tree
    }

    pub fn rows(&self) -> &[FileTreeRow] {
        &self.rows
    }

    pub fn toggle_expand(&mut self, dir: &Path) -> Result<()> {
        if !self.expanded_dirs.remove(dir) {
            self.expanded_dirs.insert(dir.to_path_buf());
        }
        self.refresh()
    }

    pub fn refresh(&mut self) -> Result<()> {
        self.rows.clear();
        let root = self.root.clone();
        self.scan_dir(&root, 0, false)?;
        Ok(())
    }

    fn scan_dir(&mut self, dir: &Path, depth: usize, parent_ignored: bool) -> Result<()> {
        let mut entries: Vec<(PathBuf, String, bool)> = Vec::new();
        if let Ok(rd) = fs::read_dir(dir) {
            for item in rd.flatten() {
                let p = item.path();
                let name = item.file_name().to_string_lossy().into_owned();
                let is_dir = p.is_dir();
                entries.push((p, name, is_dir));
            }
        }
        // Directories first, then natural case-insensitive sort
        entries.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()))
        });

        for (path, name, is_dir) in entries {
            let is_ignored = parent_ignored || DEFAULT_IGNORED_NAMES.contains(&name.as_str());
            let dot = self
                .status_dots
                .get(&path)
                .copied()
                .unwrap_or(EntryActivityDot::None);
            if self.changed_only_filter && !is_dir && dot == EntryActivityDot::None {
                continue;
            }
            let is_expanded = is_dir && self.expanded_dirs.contains(&path);
            let icon_asset = fluxicon_for_path(&path, is_dir).to_string();
            self.rows.push(FileTreeRow {
                path: path.clone(),
                name,
                depth,
                is_dir,
                is_expanded,
                is_ignored,
                icon_asset,
                activity_dot: dot,
            });
            if is_expanded && depth < 16 {
                self.scan_dir(&path, depth + 1, is_ignored)?;
            }
        }
        Ok(())
    }
}

pub fn validate_entry_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        bail!("invalid file or folder name");
    }
    if trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        bail!("filename contains illegal Windows characters");
    }
    Ok(())
}

pub fn create_file(parent: &Path, name: &str) -> Result<PathBuf> {
    validate_entry_name(name)?;
    let target = parent.join(name);
    if target.exists() {
        bail!("file already exists: {}", target.display());
    }
    fs::write(&target, "")?;
    Ok(target)
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    validate_entry_name(name)?;
    let target = parent.join(name);
    fs::create_dir_all(&target)?;
    Ok(target)
}

pub fn rename_entry(from: &Path, new_name: &str) -> Result<PathBuf> {
    validate_entry_name(new_name)?;
    let parent = from.parent().context("missing parent directory")?;
    let to = parent.join(new_name);
    fs::rename(from, &to)?;
    Ok(to)
}

pub fn delete_entry(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub struct WorkspaceWatcher {
    _watcher: RecommendedWatcher,
    pub rx: Receiver<notify::Result<Event>>,
}

impl WorkspaceWatcher {
    pub fn watch(root: &Path) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn scans_sorts_dirs_first_dims_ignored_and_performs_crud() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-exp-{nanos}"));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        let f = create_file(&root, "Cargo.toml").unwrap();
        assert!(f.exists());

        let mut tree = ExplorerTree::new(root.clone());
        assert!(tree.rows().len() >= 3);
        // Dirs come before files
        assert!(tree.rows()[0].is_dir);
        assert!(tree.rows().iter().any(|r| r.name == "target" && r.is_ignored));
        assert!(tree.rows().iter().any(|r| r.name == "Cargo.toml" && r.icon_asset == "fluxicon/cargo.svg"));

        let renamed = rename_entry(&f, "main.rs").unwrap();
        assert!(renamed.exists());
        tree.refresh().unwrap();
        assert!(tree.rows().iter().any(|r| r.name == "main.rs"));

        delete_entry(&renamed).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn live_watcher_detects_external_file_creation() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-watch-{nanos}"));
        fs::create_dir_all(&root).unwrap();
        let watcher = WorkspaceWatcher::watch(&root).unwrap();
        fs::write(root.join("baru.rs"), "fn hi() {}").unwrap();
        let got_event = watcher.rx.recv_timeout(Duration::from_secs(2)).is_ok();
        assert!(got_event);
        let _ = fs::remove_dir_all(&root);
    }
}
