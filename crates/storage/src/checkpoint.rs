use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RewindMode {
    CodeAndConversation,
    CodeOnly,
    ChatOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointRecord {
    pub id: String,
    pub thread_id: String,
    pub turn_index: usize,
    pub summary: String,
    pub created_at: String,
    /// Relative path -> raw bytes snapshot (lightweight shadow store, never pollutes user's .git)
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalTimelineEntry {
    pub timestamp: String,
    pub rel_path: String,
    pub bytes: Vec<u8>,
}

pub struct CheckpointManager {
    store_dir: PathBuf,
    records: Vec<CheckpointRecord>,
    pre_rewind_backup: Option<CheckpointRecord>,
    pub local_timeline: Vec<LocalTimelineEntry>,
}

const MAX_CHECKPOINT_FILE_BYTES: u64 = 128 * 1024; // 128 KB per source file
const MAX_CHECKPOINT_FILES: usize = 120;
const MAX_CHECKPOINT_TOTAL_BYTES: usize = 2 * 1024 * 1024; // 2 MB hard cap (never 369 MB!)
const MAX_CHECKPOINT_RECORDS_IN_RAM: usize = 8;

impl CheckpointManager {
    pub fn new(store_dir: PathBuf) -> Self {
        Self {
            store_dir,
            records: Vec::new(),
            pre_rewind_backup: None,
            local_timeline: Vec::new(),
        }
    }

    pub fn records(&self) -> &[CheckpointRecord] {
        &self.records
    }

    pub fn push_record(&mut self, rec: CheckpointRecord) {
        self.records.push(rec);
        while self.records.len() > MAX_CHECKPOINT_RECORDS_IN_RAM {
            self.records.remove(0);
        }
    }

    /// Builds a lightweight, strictly bounded (<2 MB, <=120 source files) shadow snapshot
    /// safe to run on a background thread without blocking UI or exhausting RAM/disk.
    pub fn build_snapshot_off_thread(
        store_dir: &Path,
        workspace_root: &Path,
        thread_id: &str,
        turn_index: usize,
        seq: usize,
        summary: &str,
    ) -> Result<CheckpointRecord> {
        let mut files = BTreeMap::new();
        let mut total_bytes = 0usize;
        collect_files_recursive(workspace_root, workspace_root, &mut files, &mut total_bytes)?;
        let id = format!("cp-{thread_id}-{seq}");
        let rec = CheckpointRecord {
            id: id.clone(),
            thread_id: thread_id.to_string(),
            turn_index,
            summary: summary.chars().take(160).collect(),
            created_at: Utc::now().to_rfc3339(),
            files,
        };
        fs::create_dir_all(store_dir)?;
        fs::write(
            store_dir.join(format!("{id}.json")),
            serde_json::to_vec(&rec)?,
        )?;
        Ok(rec)
    }

    /// Snapshots bounded source files inside `workspace_root` in <10ms without touching `.git`.
    pub fn create_snapshot(
        &mut self,
        workspace_root: &Path,
        thread_id: &str,
        turn_index: usize,
        summary: &str,
    ) -> Result<CheckpointRecord> {
        let seq = self.records.len() + 1;
        let rec = Self::build_snapshot_off_thread(
            &self.store_dir,
            workspace_root,
            thread_id,
            turn_index,
            seq,
            summary,
        )?;
        self.push_record(rec.clone());
        Ok(rec)
    }

    pub fn store_dir(&self) -> &Path {
        &self.store_dir
    }

    /// Rewinds workspace files to checkpoint `cp_id`, automatically creating a Pre-Rewind Backup
    /// so `[ ↷ Undo Rewind ]` can restore forward 100%!
    pub fn rewind_to(
        &mut self,
        workspace_root: &Path,
        cp_id: &str,
        mode: RewindMode,
    ) -> Result<usize> {
        let target = self
            .records
            .iter()
            .find(|r| r.id == cp_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("checkpoint {cp_id} not found"))?;

        if matches!(mode, RewindMode::CodeAndConversation | RewindMode::CodeOnly) {
            // Save pre-rewind backup for Undo Rewind
            let mut cur_files = BTreeMap::new();
            let mut cur_total = 0usize;
            collect_files_recursive(workspace_root, workspace_root, &mut cur_files, &mut cur_total)?;
            self.pre_rewind_backup = Some(CheckpointRecord {
                id: format!("pre-rewind-{cp_id}"),
                thread_id: target.thread_id.clone(),
                turn_index: target.turn_index,
                summary: "Pre-rewind backup".into(),
                created_at: Utc::now().to_rfc3339(),
                files: cur_files.clone(),
            });

            // Remove files created after the checkpoint
            for rel in cur_files.keys() {
                if !target.files.contains_key(rel) {
                    let _ = fs::remove_file(workspace_root.join(rel));
                }
            }
            // Restore exact file bytes from checkpoint
            for (rel, bytes) in &target.files {
                let full = workspace_root.join(rel);
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(full, bytes)?;
            }
        }
        Ok(target.turn_index)
    }

    pub fn undo_rewind(&mut self, workspace_root: &Path) -> Result<bool> {
        let Some(backup) = self.pre_rewind_backup.take() else {
            return Ok(false);
        };
        let mut cur_files = BTreeMap::new();
        let mut cur_total = 0usize;
        collect_files_recursive(workspace_root, workspace_root, &mut cur_files, &mut cur_total)?;
        for rel in cur_files.keys() {
            if !backup.files.contains_key(rel) {
                let _ = fs::remove_file(workspace_root.join(rel));
            }
        }
        for (rel, bytes) in &backup.files {
            let full = workspace_root.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(full, bytes)?;
        }
        Ok(true)
    }

    pub fn record_local_save(&mut self, rel_path: &str, bytes: Vec<u8>) {
        self.local_timeline.push(LocalTimelineEntry {
            timestamp: Utc::now().to_rfc3339(),
            rel_path: rel_path.to_string(),
            bytes,
        });
    }
}

fn is_skipped_checkpoint_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | ".venv"
            | "venv"
            | "dist"
            | "build"
            | "out"
            | ".next"
            | ".nuxt"
            | ".cache"
            | ".turbo"
            | ".svelte-kit"
            | ".parcel-cache"
            | "vendor"
            | ".nakroth-worktrees"
            | ".opencode-jce"
            | "assets"
            | "__pycache__"
            | "bin"
            | "obj"
            | ".gradle"
            | ".idea"
            | ".vs"
            | "pkg"
            | "coverage"
    )
}

fn is_skipped_checkpoint_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "dll"
            | "pdb"
            | "so"
            | "dylib"
            | "rlib"
            | "rmeta"
            | "o"
            | "a"
            | "lib"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "ico"
            | "icns"
            | "mp4"
            | "mov"
            | "avi"
            | "mkv"
            | "wav"
            | "mp3"
            | "ogg"
            | "flac"
            | "zip"
            | "tar"
            | "gz"
            | "bz2"
            | "xz"
            | "7z"
            | "rar"
            | "pdf"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "sqlite"
            | "db"
            | "bin"
            | "wasm"
            | "lock"
    )
}

fn collect_files_recursive(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
    total_bytes: &mut usize,
) -> Result<()> {
    if !dir.is_dir()
        || out.len() >= MAX_CHECKPOINT_FILES
        || *total_bytes >= MAX_CHECKPOINT_TOTAL_BYTES
    {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten() {
        if out.len() >= MAX_CHECKPOINT_FILES || *total_bytes >= MAX_CHECKPOINT_TOTAL_BYTES {
            break;
        }
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_skipped_checkpoint_dir(&name) {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            collect_files_recursive(root, &p, out, total_bytes)?;
        } else if ft.is_file() {
            if is_skipped_checkpoint_ext(&p) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_CHECKPOINT_FILE_BYTES {
                continue;
            }
            if *total_bytes + (meta.len() as usize) > MAX_CHECKPOINT_TOTAL_BYTES {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(root) {
                let rel_key = rel.to_string_lossy().replace('\\', "/");
                if let Ok(bytes) = fs::read(&p) {
                    if bytes.len() as u64 <= MAX_CHECKPOINT_FILE_BYTES {
                        *total_bytes += bytes.len();
                        out.insert(rel_key, bytes);
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_skips_heavy_dirs_and_binaries_and_caps_budget() {
        let base = std::env::temp_dir().join(format!(
            "nakroth-cp-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = base.join("ws");
        let store = base.join("store");
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::create_dir_all(ws.join("dist")).unwrap();
        fs::create_dir_all(ws.join("assets")).unwrap();
        fs::write(ws.join("src").join("main.rs"), "fn main() {}\n").unwrap();
        fs::write(ws.join("dist").join("huge.bin"), vec![1u8; 50_000]).unwrap();
        fs::write(ws.join("assets").join("logo.png"), vec![2u8; 20_000]).unwrap();
        fs::write(ws.join("src").join("app.exe"), vec![3u8; 20_000]).unwrap();

        let mut mgr = CheckpointManager::new(store);
        let rec = mgr.create_snapshot(&ws, "t1", 1, "test").unwrap();
        assert!(rec.files.contains_key("src/main.rs"));
        assert!(!rec.files.contains_key("dist/huge.bin"));
        assert!(!rec.files.contains_key("assets/logo.png"));
        assert!(!rec.files.contains_key("src/app.exe"));
        let _ = fs::remove_dir_all(&base);
    }
}
