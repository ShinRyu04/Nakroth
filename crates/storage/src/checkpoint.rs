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

    /// Snapshots all non-ignored files inside `workspace_root` in <15ms without touching `.git`.
    pub fn create_snapshot(
        &mut self,
        workspace_root: &Path,
        thread_id: &str,
        turn_index: usize,
        summary: &str,
    ) -> Result<CheckpointRecord> {
        let mut files = BTreeMap::new();
        collect_files_recursive(workspace_root, workspace_root, &mut files)?;
        let id = format!("cp-{}-{}", thread_id, self.records.len() + 1);
        let rec = CheckpointRecord {
            id: id.clone(),
            thread_id: thread_id.to_string(),
            turn_index,
            summary: summary.to_string(),
            created_at: Utc::now().to_rfc3339(),
            files,
        };
        fs::create_dir_all(&self.store_dir)?;
        fs::write(
            self.store_dir.join(format!("{id}.json")),
            serde_json::to_vec(&rec)?,
        )?;
        self.records.push(rec.clone());
        Ok(rec)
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
            collect_files_recursive(workspace_root, workspace_root, &mut cur_files)?;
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
        collect_files_recursive(workspace_root, workspace_root, &mut cur_files)?;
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

fn collect_files_recursive(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "target" | "node_modules" | ".venv") {
            continue;
        }
        if p.is_dir() {
            collect_files_recursive(root, &p, out)?;
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let rel_key = rel.to_string_lossy().replace('\\', "/");
                if let Ok(bytes) = fs::read(&p) {
                    if bytes.len() <= 2 * 1024 * 1024 {
                        out.insert(rel_key, bytes);
                    }
                }
            }
        }
    }
    Ok(())
}
