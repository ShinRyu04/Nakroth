use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorTab {
    pub id: u64,
    pub path: PathBuf,
    pub title: String,
    pub is_preview: bool,
    pub is_pinned: bool,
    pub is_dirty: bool,
    pub scroll_row: usize,
    pub cursor_offset: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditorGroupPane {
    pub id: u64,
    pub tabs: Vec<EditorTab>,
    pub active_index: Option<usize>,
}

impl EditorGroupPane {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            tabs: Vec::new(),
            active_index: None,
        }
    }

    pub fn open_tab(&mut self, id: u64, path: PathBuf, preview: bool) {
        if let Some(existing) = self.tabs.iter().position(|t| t.path == path) {
            if !preview {
                self.tabs[existing].is_preview = false;
            }
            self.active_index = Some(existing);
            return;
        }
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();
        let tab = EditorTab {
            id,
            path,
            title,
            is_preview: preview,
            is_pinned: false,
            is_dirty: false,
            scroll_row: 0,
            cursor_offset: 0,
        };
        if preview {
            if let Some(prev_idx) = self.tabs.iter().position(|t| t.is_preview && !t.is_pinned) {
                self.tabs[prev_idx] = tab;
                self.active_index = Some(prev_idx);
                return;
            }
        }
        self.tabs.push(tab);
        self.active_index = Some(self.tabs.len() - 1);
    }

    pub fn promote_preview(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.is_preview = false;
        }
    }

    pub fn toggle_pin(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let now_pinned = !self.tabs[idx].is_pinned;
        self.tabs[idx].is_pinned = now_pinned;
        if now_pinned {
            self.tabs[idx].is_preview = false;
            let tab = self.tabs.remove(idx);
            let insert_pos = self.tabs.iter().take_while(|t| t.is_pinned).count();
            self.tabs.insert(insert_pos, tab);
            self.active_index = Some(insert_pos);
        }
    }

    pub fn close_tab(&mut self, idx: usize) -> Option<EditorTab> {
        if idx >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_index = None;
        } else {
            self.active_index = Some(idx.min(self.tabs.len() - 1));
        }
        Some(removed)
    }

    pub fn close_others(&mut self, keep_idx: usize) -> Vec<EditorTab> {
        let mut closed = Vec::new();
        let mut kept = Vec::new();
        for (i, tab) in self.tabs.drain(..).enumerate() {
            if i == keep_idx || tab.is_pinned {
                kept.push(tab);
            } else {
                closed.push(tab);
            }
        }
        self.tabs = kept;
        self.active_index = if self.tabs.is_empty() {
            None
        } else {
            Some(self.tabs.len() - 1)
        };
        closed
    }

    pub fn close_saved(&mut self) -> Vec<EditorTab> {
        let mut closed = Vec::new();
        let mut kept = Vec::new();
        for tab in self.tabs.drain(..) {
            if tab.is_dirty || tab.is_pinned {
                kept.push(tab);
            } else {
                closed.push(tab);
            }
        }
        self.tabs = kept;
        self.active_index = if self.tabs.is_empty() { None } else { Some(0) };
        closed
    }

    /// Disambiguates duplicate filenames (e.g. `crates/a/mod.rs` vs `crates/b/mod.rs`).
    pub fn disambiguated_labels(&self) -> Vec<String> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for t in &self.tabs {
            *counts.entry(t.title.as_str()).or_insert(0) += 1;
        }
        self.tabs
            .iter()
            .map(|t| {
                if counts.get(t.title.as_str()).copied().unwrap_or(0) > 1 {
                    let parent = t
                        .path
                        .parent()
                        .and_then(Path::file_name)
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    if parent.is_empty() {
                        t.title.clone()
                    } else {
                        format!("{parent}/{}", t.title)
                    }
                } else {
                    t.title.clone()
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorGrid {
    pub axis: SplitAxis,
    pub panes: Vec<EditorGroupPane>,
    pub active_pane_idx: usize,
    pub closed_history: Vec<EditorTab>,
    next_id: u64,
}

impl Default for EditorGrid {
    fn default() -> Self {
        Self {
            axis: SplitAxis::Horizontal,
            panes: vec![EditorGroupPane::new(1)],
            active_pane_idx: 0,
            closed_history: Vec::new(),
            next_id: 2,
        }
    }
}

impl EditorGrid {
    pub fn open_file(&mut self, path: PathBuf, preview: bool) {
        let id = self.next_id;
        self.next_id += 1;
        if let Some(pane) = self.panes.get_mut(self.active_pane_idx) {
            pane.open_tab(id, path, preview);
        }
    }

    pub fn split_active(&mut self, axis: SplitAxis) -> usize {
        self.axis = axis;
        let id = self.next_id;
        self.next_id += 1;
        let mut new_pane = EditorGroupPane::new(id);
        if let Some(cur) = self.panes.get(self.active_pane_idx) {
            if let Some(act) = cur.active_index.and_then(|i| cur.tabs.get(i)) {
                let tid = self.next_id;
                self.next_id += 1;
                new_pane.open_tab(tid, act.path.clone(), false);
            }
        }
        self.panes.push(new_pane);
        self.active_pane_idx = self.panes.len() - 1;
        self.active_pane_idx
    }

    pub fn close_active_tab(&mut self) -> Option<EditorTab> {
        let (removed, pane_empty) = {
            let pane = self.panes.get_mut(self.active_pane_idx)?;
            let idx = pane.active_index?;
            let removed = pane.close_tab(idx)?;
            (removed, pane.tabs.is_empty())
        };
        self.push_closed_history(removed.clone());
        // Collapse empty split pane if >1 pane exists
        if pane_empty && self.panes.len() > 1 {
            self.panes.remove(self.active_pane_idx);
            self.active_pane_idx = self.active_pane_idx.min(self.panes.len() - 1);
        }
        Some(removed)
    }

    pub fn reopen_closed_tab(&mut self) -> Option<EditorTab> {
        let tab = self.closed_history.pop()?;
        if let Some(pane) = self.panes.get_mut(self.active_pane_idx) {
            pane.open_tab(tab.id, tab.path.clone(), false);
            if let Some(act) = pane.active_index.and_then(|i| pane.tabs.get_mut(i)) {
                act.scroll_row = tab.scroll_row;
                act.cursor_offset = tab.cursor_offset;
            }
        }
        Some(tab)
    }

    pub fn handle_external_file_drop(&mut self, paths: Vec<PathBuf>) -> usize {
        let mut opened = 0;
        for p in paths {
            if !p.is_dir() {
                self.open_file(p, false);
                opened += 1;
            }
        }
        opened
    }

    fn push_closed_history(&mut self, tab: EditorTab) {
        self.closed_history.push(tab);
        if self.closed_history.len() > 30 {
            self.closed_history.remove(0);
        }
    }
}
