use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatDateBucket {
    Today,
    Yesterday,
    Previous7Days,
    Earlier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSessionSummary {
    pub id: String,
    pub title: String,
    pub bucket: ChatDateBucket,
    pub is_running: bool,
    pub project_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloatingModifiedFileCard {
    pub path: PathBuf,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub active_edit_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentArtifactPane {
    pub title: String,
    pub path: PathBuf,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChatModeState {
    pub search_query: String,
    pub general_chats: Vec<ChatSessionSummary>,
    pub editor_threads: Vec<ChatSessionSummary>,
    pub active_chat_id: Option<String>,
    pub document_split: Option<DocumentArtifactPane>,
    pub floating_files: Vec<FloatingModifiedFileCard>,
    pub floating_files_visible: bool,
    pub follow_agent_enabled: bool,
}

impl ChatModeState {
    pub fn new_chat(&mut self, title: &str) -> String {
        let id = format!("chat-{}", self.general_chats.len() + 1);
        self.general_chats.insert(
            0,
            ChatSessionSummary {
                id: id.clone(),
                title: title.to_string(),
                bucket: ChatDateBucket::Today,
                is_running: false,
                project_name: None,
            },
        );
        self.active_chat_id = Some(id.clone());
        id
    }

    pub fn filtered_chats(&self) -> Vec<&ChatSessionSummary> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.general_chats
            .iter()
            .filter(|c| q.is_empty() || c.title.to_ascii_lowercase().contains(&q))
            .collect()
    }

    pub fn running_editor_thread_counts(&self) -> (usize, usize) {
        let running = self.editor_threads.iter().filter(|t| t.is_running).count();
        (running, self.editor_threads.len())
    }

    pub fn open_generated_document(&mut self, title: &str, path: PathBuf, content: String) {
        self.document_split = Some(DocumentArtifactPane {
            title: title.to_string(),
            path,
            content,
        });
    }

    pub fn record_floating_file_change(&mut self, path: PathBuf, added: usize, removed: usize, line: Option<usize>) {
        self.floating_files_visible = true;
        if let Some(existing) = self.floating_files.iter_mut().find(|f| f.path == path) {
            existing.added_lines += added;
            existing.removed_lines += removed;
            existing.active_edit_line = line;
        } else {
            self.floating_files.push(FloatingModifiedFileCard {
                path,
                added_lines: added,
                removed_lines: removed,
                active_edit_line: line,
            });
        }
    }
}
