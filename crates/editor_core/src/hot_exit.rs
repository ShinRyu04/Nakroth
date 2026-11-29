use crate::encoding::{FileEncoding, LineEnding};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoSaveMode {
    Off,
    AfterDelay(u64),
    OnFocusChange,
    OnWindowChange,
}

impl Default for AutoSaveMode {
    fn default() -> Self {
        Self::AfterDelay(1000)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotExitSnapshot {
    pub buffer_id: u64,
    pub file_path: Option<PathBuf>,
    pub title: String,
    pub unsaved_content: String,
    pub encoding: FileEncoding,
    pub has_bom: bool,
    pub line_ending: LineEnding,
    pub cursor_offsets: Vec<(usize, usize)>,
    pub scroll_row: usize,
}

pub fn workspace_hash(workspace_root: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(workspace_root.as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..8])
}

pub fn hot_exit_file_path(base_dir: &Path, workspace_root: &str, buffer_id: u64) -> PathBuf {
    base_dir
        .join(workspace_hash(workspace_root))
        .join(format!("{buffer_id}.hot"))
}

pub fn save_hot_exit_snapshot(
    base_dir: &Path,
    workspace_root: &str,
    snapshot: &HotExitSnapshot,
) -> Result<PathBuf> {
    let path = hot_exit_file_path(base_dir, workspace_root, snapshot.buffer_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_vec(snapshot)?;
    fs::write(&path, body)?;
    Ok(path)
}

pub fn remove_hot_exit_snapshot(base_dir: &Path, workspace_root: &str, buffer_id: u64) -> Result<()> {
    let path = hot_exit_file_path(base_dir, workspace_root, buffer_id);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn load_workspace_hot_exit(base_dir: &Path, workspace_root: &str) -> Result<Vec<HotExitSnapshot>> {
    let dir = base_dir.join(workspace_hash(workspace_root));
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("hot") {
            if let Ok(bytes) = fs::read(&p) {
                if let Ok(snap) = serde_json::from_slice::<HotExitSnapshot>(&bytes) {
                    out.push(snap);
                }
            }
        }
    }
    out.sort_by_key(|s| s.buffer_id);
    Ok(out)
}
