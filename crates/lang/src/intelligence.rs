use crate::lsp::{LspPosition, LspRange};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompletionKind {
    Function,
    Method,
    Struct,
    Enum,
    Field,
    Variable,
    Keyword,
    Module,
    Snippet,
}

impl CompletionKind {
    /// Zero-Blue icon glyph & hex color per Nakroth UI Spec.
    pub fn badge(self) -> (&'static str, &'static str) {
        match self {
            Self::Function | Self::Method => ("ƒ", "#fbbf24"),
            Self::Struct | Self::Enum => ("S", "#fb923c"),
            Self::Field | Self::Variable => ("v", "#f4afab"),
            Self::Keyword => ("k", "#ff4d6d"),
            Self::Module => ("M", "#34d399"),
            Self::Snippet => ("◊", "#c084fc"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionCandidate {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: String,
    pub is_snippet: bool,
    pub additional_imports: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CompletionMenuState {
    pub open: bool,
    pub prefix: String,
    pub candidates: Vec<CompletionCandidate>,
    pub selected_idx: usize,
}

impl CompletionMenuState {
    pub fn filtered(&self) -> Vec<&CompletionCandidate> {
        let needle = self.prefix.to_ascii_lowercase();
        let mut out: Vec<(i32, &CompletionCandidate)> = self
            .candidates
            .iter()
            .filter_map(|c| {
                if needle.is_empty() {
                    return Some((0, c));
                }
                let hay = c.label.to_ascii_lowercase();
                if hay.starts_with(&needle) {
                    Some((100 - hay.len() as i32, c))
                } else if hay.contains(&needle) {
                    Some((50 - hay.len() as i32, c))
                } else {
                    None
                }
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out.into_iter().map(|(_, c)| c).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoverInfo {
    pub signature: String,
    pub markdown_doc: String,
    pub range: Option<LspRange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureHelpInfo {
    pub label: String,
    pub parameters: Vec<String>,
    pub active_parameter: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavLocation {
    pub file: PathBuf,
    pub position: LspPosition,
}

#[derive(Debug, Default)]
pub struct NavigationBackstack {
    back: Vec<NavLocation>,
    forward: Vec<NavLocation>,
}

impl NavigationBackstack {
    pub fn record_jump(&mut self, from: NavLocation) {
        self.back.push(from);
        self.forward.clear();
    }

    pub fn go_back(&mut self, current: NavLocation) -> Option<NavLocation> {
        let prev = self.back.pop()?;
        self.forward.push(current);
        Some(prev)
    }

    pub fn go_forward(&mut self, current: NavLocation) -> Option<NavLocation> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceTextEdit {
    pub range: LspRange,
    pub new_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceRenameEdit {
    pub changes: HashMap<PathBuf, Vec<WorkspaceTextEdit>>,
}

impl WorkspaceRenameEdit {
    pub fn affected_file_count(&self) -> usize {
        self.changes.len()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeActionItem {
    pub title: String,
    pub kind: String,
    pub is_ai_refactor: bool,
}

pub fn build_code_actions_with_ai_fallback(mut lsp_actions: Vec<CodeActionItem>) -> Vec<CodeActionItem> {
    lsp_actions.push(CodeActionItem {
        title: "✳ Refactor / Fix with AI Agent".to_string(),
        kind: "nakroth.ai.refactor".to_string(),
        is_ai_refactor: true,
    });
    lsp_actions
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlayHintItem {
    pub position: LspPosition,
    pub label: String,
    pub is_type_hint: bool,
}
