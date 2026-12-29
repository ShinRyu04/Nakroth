use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindingEntry {
    pub keystroke: String,
    pub action: String,
    pub context: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct KeymapRegistry {
    bindings: Vec<KeybindingEntry>,
    index: HashMap<String, String>,
    pending_chord: Option<String>,
}

impl KeymapRegistry {
    pub fn with_defaults() -> Self {
        let defaults = vec![
            ("ctrl-o", "workspace::OpenProject", None, "Open Project / Worktree"),
            ("ctrl-p", "workspace::QuickOpenFile", None, "Quick Open File"),
            ("ctrl-shift-p", "workspace::CommandPalette", None, "Command Palette"),
            ("f1", "workspace::CommandPalette", None, "Command Palette"),
            ("ctrl-shift-a", "workspace::StartAiThread", None, "Start AI Thread"),
            ("ctrl-1", "workspace::SwitchModeEditor", None, "Switch to Editor Mode"),
            ("ctrl-2", "workspace::SwitchModeFleet", None, "Switch to Fleet Mode"),
            ("ctrl-3", "workspace::SwitchModeChat", None, "Switch to Chat Mode"),
            ("ctrl-4", "workspace::SwitchModeCreator", None, "Switch to Creator Mode"),
            ("ctrl-b", "workspace::ToggleLeftSidebar", None, "Toggle Left Sidebar"),
            ("ctrl-j", "workspace::ToggleBottomPanel", None, "Toggle Bottom Panel"),
            ("ctrl-l", "workspace::ToggleRightAiPanel", None, "Toggle Right AI Panel"),
            ("ctrl-k ctrl-s", "workspace::OpenShortcutsSheet", None, "Open Keyboard Shortcuts"),
            ("ctrl-,", "workspace::OpenSettings", None, "Open Settings"),
            ("ctrl-shift-x", "workspace::OpenExtensions", None, "Open VS Code Marketplace (.vsix)"),
            ("ctrl-shift-f", "workspace::GlobalSearch", None, "Global Search in Workspace"),
            ("ctrl-s", "editor::Save", Some("Editor"), "Save Active File"),
            ("ctrl-f", "editor::Find", Some("Editor"), "Find in File"),
            ("ctrl-h", "editor::Replace", Some("Editor"), "Replace in File"),
            ("ctrl-d", "editor::AddNextOccurrence", Some("Editor"), "Add Next Occurrence"),
            ("ctrl-shift-l", "editor::SelectAllOccurrences", Some("Editor"), "Select All Occurrences"),
            ("alt-z", "editor::ToggleSoftWrap", Some("Editor"), "Toggle Soft Wrap"),
            ("alt-m", "editor::ToggleMinimap", Some("Editor"), "Toggle Minimap"),
            ("f12", "lsp::GoToDefinition", Some("Editor"), "Go to Definition"),
            ("f2", "lsp::RenameSymbol", Some("Editor"), "Rename Symbol"),
        ];
        let mut reg = Self::default();
        for (k, a, c, d) in defaults {
            reg.bind(k, a, c.map(str::to_string), d);
        }
        reg
    }

    pub fn bind(&mut self, keystroke: &str, action: &str, context: Option<String>, description: &str) {
        let norm = normalize_keystroke(keystroke);
        if let Some(existing) = self.bindings.iter_mut().find(|b| b.action == action) {
            let old = existing.keystroke.clone();
            if self.index.get(&old).map(String::as_str) == Some(action) {
                self.index.remove(&old);
            }
            existing.keystroke = norm.clone();
            self.index.insert(norm, action.to_string());
            return;
        }
        self.index.insert(norm.clone(), action.to_string());
        self.bindings.push(KeybindingEntry {
            keystroke: norm,
            action: action.to_string(),
            context,
            description: description.to_string(),
        });
    }

    /// Rebinds an existing action to a new keystroke, cleaning up the previous index mapping.
    pub fn rebind(&mut self, action: &str, new_keystroke: &str) -> bool {
        let norm = normalize_keystroke(new_keystroke);
        if norm.is_empty() {
            return false;
        }
        if let Some(existing) = self.bindings.iter_mut().find(|b| b.action == action) {
            let old = existing.keystroke.clone();
            if self.index.get(&old).map(String::as_str) == Some(action) {
                self.index.remove(&old);
            }
            existing.keystroke = norm.clone();
            self.index.insert(norm, action.to_string());
            true
        } else {
            false
        }
    }

    pub fn reset_to_defaults(&mut self) {
        *self = Self::with_defaults();
    }

    /// Resolves single keystrokes or 2-key chords (e.g. `ctrl-k` then `ctrl-s`).
    pub fn dispatch_keystroke(&mut self, keystroke: &str) -> Option<String> {
        let norm = normalize_keystroke(keystroke);
        if let Some(prefix) = self.pending_chord.take() {
            let chord = format!("{prefix} {norm}");
            if let Some(act) = self.index.get(&chord) {
                return Some(act.clone());
            }
        }
        let prefix_match = format!("{norm} ");
        if self.index.keys().any(|k| k.starts_with(&prefix_match)) {
            self.pending_chord = Some(norm);
            return None;
        }
        self.index.get(&norm).cloned()
    }

    pub fn resolve(&self, keystroke: &str) -> Option<&str> {
        self.index
            .get(&normalize_keystroke(keystroke))
            .map(String::as_str)
    }

    pub fn detect_conflicts(&self) -> Vec<(String, Vec<String>)> {
        let mut map: HashMap<&str, Vec<String>> = HashMap::new();
        for b in &self.bindings {
            map.entry(b.keystroke.as_str())
                .or_default()
                .push(b.action.clone());
        }
        map.into_iter()
            .filter(|(_, actions)| actions.len() > 1)
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(&self.bindings)?)?;
        Ok(())
    }

    pub fn load_overrides(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        let raw = fs::read_to_string(path)?;
        let entries: Vec<KeybindingEntry> = serde_json::from_str(&raw)?;
        for e in entries {
            self.bind(&e.keystroke, &e.action, e.context, &e.description);
        }
        Ok(())
    }

    pub fn all(&self) -> &[KeybindingEntry] {
        &self.bindings
    }

    /// Returns a comprehensive categorized catalog of 150 IDE shortcuts, overlaying any user
    /// custom keybindings from this `KeymapRegistry`.
    pub fn active_cheat_sheet_entries(&self) -> Vec<(&'static str, &KeybindingEntry)> {
        self.bindings.iter().filter(|binding| {
            self.resolve(&binding.keystroke) == Some(binding.action.as_str())
        }).map(|binding| {
            let category = BUILTIN_CHEAT_SHEET_SHORTCUTS.iter()
                .find(|entry| entry.2 == binding.action)
                .map(|entry| entry.0)
                .unwrap_or("Custom");
            (category, binding)
        }).collect()
    }

    pub fn cheat_sheet_entries(&self) -> Vec<CheatSheetEntry> {
        let mut custom_map: HashMap<&str, &str> = HashMap::new();
        for b in &self.bindings {
            custom_map.insert(b.action.as_str(), b.keystroke.as_str());
        }
        BUILTIN_CHEAT_SHEET_SHORTCUTS
            .iter()
            .map(|&(category, keystroke, action, description)| {
                let effective = custom_map.get(action).copied().unwrap_or(keystroke);
                CheatSheetEntry {
                    category,
                    keystroke: effective.to_string(),
                    action,
                    description,
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheatSheetEntry {
    pub category: &'static str,
    pub keystroke: String,
    pub action: &'static str,
    pub description: &'static str,
}

const BUILTIN_CHEAT_SHEET_SHORTCUTS: &[(&str, &str, &str, &str)] = &[
    // Global & Workspace (16)
    ("Global", "ctrl-shift-p", "workspace::CommandPalette", "Open Command Palette"),
    ("Global", "f1", "workspace::CommandPalette", "Open Command Palette (Alt)"),
    ("Global", "ctrl-p", "workspace::QuickOpenFile", "Quick Open File by Name"),
    ("Global", "ctrl-o", "workspace::OpenProject", "Open Project / Folder"),
    ("Global", "ctrl-shift-o", "workspace::OpenProjectSwitcher", "Switch Recent Project"),
    ("Global", "ctrl-k ctrl-s", "workspace::OpenShortcutsSheet", "Open Shortcut Cheat Sheet"),
    ("Global", "ctrl-shift-?", "workspace::OpenShortcutsSheet", "Toggle Shortcut Cheat Sheet Overlay"),
    ("Global", "ctrl-,", "workspace::OpenSettings", "Open Settings"),
    ("Global", "ctrl-shift-x", "workspace::OpenExtensions", "Open Extensions Marketplace (.vsix)"),
    ("Global", "ctrl-shift-k", "workspace::OpenSshPicker", "Connect Remote SSH Host / VPS"),
    ("Global", "ctrl-shift-d", "workspace::OpenProjectDashboard", "Open Project Dashboard"),
    ("Global", "ctrl-q", "workspace::Quit", "Quit Nakroth (with Quit Guard)"),
    ("Global", "ctrl-shift-n", "workspace::NewWindow", "Open New Window"),
    ("Global", "f11", "workspace::ToggleFullScreen", "Toggle Full Screen"),
    ("Global", "ctrl-=", "workspace::ZoomIn", "Zoom Interface In"),
    ("Global", "ctrl--", "workspace::ZoomOut", "Zoom Interface Out"),
    // Modes & Panels (14)
    ("Modes & Panels", "ctrl-1", "workspace::SwitchModeEditor", "Switch to Editor Mode"),
    ("Modes & Panels", "ctrl-2", "workspace::SwitchModeFleet", "Switch to Fleet Mode"),
    ("Modes & Panels", "ctrl-3", "workspace::SwitchModeChat", "Switch to Chat Mode"),
    ("Modes & Panels", "ctrl-4", "workspace::SwitchModeCreator", "Switch to Creator Mode"),
    ("Modes & Panels", "ctrl-b", "workspace::ToggleLeftSidebar", "Toggle Left Explorer Sidebar"),
    ("Modes & Panels", "ctrl-j", "workspace::ToggleBottomPanel", "Toggle Bottom Terminal Panel"),
    ("Modes & Panels", "ctrl-l", "workspace::ToggleRightAiPanel", "Toggle Right AI Panel"),
    ("Modes & Panels", "ctrl-shift-e", "sidebar::FocusExplorer", "Focus File Explorer"),
    ("Modes & Panels", "ctrl-shift-g", "sidebar::FocusSourceControl", "Focus Git Source Control"),
    ("Modes & Panels", "ctrl-shift-y", "panel::FocusDebugConsole", "Focus Debug Console / Output"),
    ("Modes & Panels", "ctrl-shift-u", "panel::FocusOutput", "Focus Output Channels"),
    ("Modes & Panels", "ctrl-shift-m", "panel::FocusProblems", "Focus Diagnostics / Problems"),
    ("Modes & Panels", "ctrl-`", "terminal::FocusOrToggle", "Focus Integrated Terminal"),
    ("Modes & Panels", "escape", "workspace::DismissOverlay", "Dismiss Active Modal / Overlay"),
    // File & Tabs (15)
    ("Files & Tabs", "ctrl-n", "editor::NewFile", "Create New Untitled File"),
    ("Files & Tabs", "ctrl-s", "editor::Save", "Save Active File (auto-uploads SSH)"),
    ("Files & Tabs", "ctrl-shift-s", "editor::SaveAll", "Save All Modified Tabs"),
    ("Files & Tabs", "ctrl-w", "tabs::CloseActive", "Close Active Editor Tab"),
    ("Files & Tabs", "ctrl-shift-w", "tabs::CloseSaved", "Close All Saved Tabs"),
    ("Files & Tabs", "ctrl-shift-t", "tabs::ReopenClosed", "Reopen Last Closed Tab"),
    ("Files & Tabs", "ctrl-tab", "tabs::NextTab", "Switch to Next Editor Tab"),
    ("Files & Tabs", "ctrl-shift-tab", "tabs::PrevTab", "Switch to Previous Editor Tab"),
    ("Files & Tabs", "ctrl-\\", "tabs::SplitRight", "Split Editor Right"),
    ("Files & Tabs", "ctrl-k ctrl-d", "tabs::CompareDiff", "Compare Tab Diff Review"),
    ("Files & Tabs", "alt-1", "tabs::FocusTab1", "Jump to Tab 1"),
    ("Files & Tabs", "alt-2", "tabs::FocusTab2", "Jump to Tab 2"),
    ("Files & Tabs", "alt-3", "tabs::FocusTab3", "Jump to Tab 3"),
    ("Files & Tabs", "alt-9", "tabs::FocusLastTab", "Jump to Last Tab"),
    ("Files & Tabs", "f5", "editor::ReloadFromDisk", "Reload Active File From Disk"),
    // Editor & Editing (26)
    ("Editor", "ctrl-z", "editor::Undo", "Undo Edit"),
    ("Editor", "ctrl-y", "editor::Redo", "Redo Edit"),
    ("Editor", "ctrl-shift-z", "editor::RedoAlt", "Redo Edit (Alt)"),
    ("Editor", "ctrl-x", "editor::Cut", "Cut Selection or Line"),
    ("Editor", "ctrl-c", "editor::Copy", "Copy Selection or Line"),
    ("Editor", "ctrl-v", "editor::Paste", "Paste From Clipboard"),
    ("Editor", "ctrl-a", "editor::SelectAll", "Select Entire Document"),
    ("Editor", "ctrl-/", "editor::ToggleLineComment", "Toggle Line Comment"),
    ("Editor", "shift-alt-a", "editor::ToggleBlockComment", "Toggle Block Comment"),
    ("Editor", "ctrl-shift-a", "workspace::StartAiThread", "Start New AI Thread / Inline Edit"),
    ("Editor", "ctrl-enter", "editor::InsertLineBelow", "Insert Line Below"),
    ("Editor", "ctrl-shift-enter", "editor::InsertLineAbove", "Insert Line Above"),
    ("Editor", "ctrl-shift-k", "editor::DeleteLine", "Delete Current Line"),
    ("Editor", "alt-up", "editor::MoveLineUp", "Move Line / Selection Up"),
    ("Editor", "alt-down", "editor::MoveLineDown", "Move Line / Selection Down"),
    ("Editor", "shift-alt-up", "editor::CopyLineUp", "Duplicate Line Up"),
    ("Editor", "shift-alt-down", "editor::CopyLineDown", "Duplicate Line Down"),
    ("Editor", "tab", "editor::Indent", "Indent Selection"),
    ("Editor", "shift-tab", "editor::Outdent", "Outdent Selection"),
    ("Editor", "ctrl-]", "editor::IndentLine", "Indent Current Line"),
    ("Editor", "ctrl-[", "editor::OutdentLine", "Outdent Current Line"),
    ("Editor", "alt-z", "editor::ToggleSoftWrap", "Toggle Soft Line Wrap"),
    ("Editor", "alt-m", "editor::ToggleMinimap", "Toggle Code Minimap"),
    ("Editor", "ctrl-shift-i", "editor::FormatDocument", "Format Active Document"),
    ("Editor", "ctrl-k ctrl-f", "editor::FormatSelection", "Format Selected Range"),
    ("Editor", "ctrl-space", "editor::TriggerSuggest", "Trigger Autocomplete / LSP"),
    ("Editor", "alt-\\", "editor::TriggerInlineCompletion", "Trigger Ghost Text Suggestion"),
    // Multi-Cursor & Selection (12)
    ("Multi-Cursor", "ctrl-d", "editor::AddNextOccurrence", "Select Next Matching Occurrence"),
    ("Multi-Cursor", "ctrl-shift-l", "editor::SelectAllOccurrences", "Select All Matching Occurrences"),
    ("Multi-Cursor", "ctrl-alt-up", "editor::AddCursorAbove", "Add Cursor Above"),
    ("Multi-Cursor", "ctrl-alt-down", "editor::AddCursorBelow", "Add Cursor Below"),
    ("Multi-Cursor", "alt-click", "editor::AddCursorAtClick", "Add Cursor at Mouse Position"),
    ("Multi-Cursor", "ctrl-u", "editor::UndoCursor", "Undo Last Cursor Operation"),
    ("Multi-Cursor", "ctrl-l", "editor::SelectLine", "Expand Selection to Full Line"),
    ("Multi-Cursor", "shift-alt-right", "editor::ExpandSelection", "Smart Expand Selection"),
    ("Multi-Cursor", "shift-alt-left", "editor::ShrinkSelection", "Smart Shrink Selection"),
    ("Multi-Cursor", "ctrl-shift-\\", "editor::JumpToBracket", "Jump to Matching Bracket"),
    ("Multi-Cursor", "ctrl-k ctrl-k", "editor::AddBookmark", "Toggle Line Bookmark"),
    ("Multi-Cursor", "shift-alt-i", "editor::CursorsAtLineEnds", "Add Cursors to Selected Line Ends"),
    // Search & Navigation (18)
    ("Search & Nav", "ctrl-f", "editor::Find", "Find in Active Editor / Terminal / Chat"),
    ("Search & Nav", "ctrl-h", "editor::Replace", "Find and Replace in File"),
    ("Search & Nav", "f3", "editor::FindNext", "Jump to Next Search Match"),
    ("Search & Nav", "shift-f3", "editor::FindPrev", "Jump to Previous Search Match"),
    ("Search & Nav", "ctrl-shift-f", "workspace::GlobalSearch", "Search Across Entire Workspace"),
    ("Search & Nav", "ctrl-shift-h", "workspace::GlobalReplace", "Replace Across Entire Workspace"),
    ("Search & Nav", "ctrl-g", "editor::GoToLine", "Go to Line Number"),
    ("Search & Nav", "ctrl-shift-o", "lsp::GoToSymbolInFile", "Go to Symbol in File"),
    ("Search & Nav", "ctrl-t", "lsp::GoToSymbolWorkspace", "Go to Symbol in Workspace"),
    ("Search & Nav", "f12", "lsp::GoToDefinition", "Go to Symbol Definition"),
    ("Search & Nav", "alt-f12", "lsp::PeekDefinition", "Peek Symbol Definition"),
    ("Search & Nav", "shift-f12", "lsp::FindReferences", "Find All Symbol References"),
    ("Search & Nav", "f2", "lsp::RenameSymbol", "Rename Symbol Across Project"),
    ("Search & Nav", "ctrl-.", "lsp::QuickFix", "Show LSP Quick Fixes / Code Actions"),
    ("Search & Nav", "f8", "lsp::NextDiagnostic", "Jump to Next Error / Warning"),
    ("Search & Nav", "shift-f8", "lsp::PrevDiagnostic", "Jump to Previous Error / Warning"),
    ("Search & Nav", "alt-left", "nav::NavigateBack", "Navigate Back in History"),
    ("Search & Nav", "alt-right", "nav::NavigateForward", "Navigate Forward in History"),
    // AI Chat & Agent Composer (22)
    ("AI & Chat", "ctrl-enter", "ai::SendPrompt", "Send AI Prompt / Confirm Action"),
    ("AI & Chat", "shift-enter", "ai::InsertNewline", "Insert Newline in Composer"),
    ("AI & Chat", "escape", "ai::StopTurnOrClearSelection", "Stop Active Turn / Clear Selection"),
    ("AI & Chat", "ctrl-c", "ai::CopyTranscriptSelection", "Copy Selected Chat Text"),
    ("AI & Chat", "up", "ai::PromptHistoryPrev", "Recall Previous Prompt from History"),
    ("AI & Chat", "down", "ai::PromptHistoryNext", "Next Prompt in History"),
    ("AI & Chat", "@", "ai::MentionFile", "Attach File Context via @ Search"),
    ("AI & Chat", "/", "ai::SlashCommand", "Open AI Slash Command Menu (/fork, /compact)"),
    ("AI & Chat", "ctrl-k ctrl-c", "ai::CompactThread", "Run /compact on Active Thread"),
    ("AI & Chat", "ctrl-k ctrl-f", "ai::ForkThread", "Run /fork to Branch Current Thread"),
    ("AI & Chat", "ctrl-m", "ai::CycleModel", "Open Model Picker Matrix"),
    ("AI & Chat", "ctrl-shift-m", "ai::ToggleReasoningEffort", "Cycle Reasoning / Effort Level"),
    ("AI & Chat", "ctrl-shift-p", "ai::SwitchAgentProvider", "Switch CLI Agent Provider"),
    ("AI & Chat", "ctrl-shift-h", "ai::OpenThreadHistory", "Open Synced Thread History Drawer"),
    ("AI & Chat", "alt-up", "ai::JumpPrevUserPrompt", "Jump to Previous User Prompt"),
    ("AI & Chat", "alt-down", "ai::JumpNextUserPrompt", "Jump to Next User Prompt"),
    ("AI & Chat", "ctrl-alt-y", "ai::ApprovePendingTool", "Approve Pending Agent Tool Call"),
    ("AI & Chat", "ctrl-alt-n", "ai::RejectPendingTool", "Reject Pending Agent Tool Call"),
    ("AI & Chat", "ctrl-shift-v", "ai::PasteImageContext", "Paste Clipboard Screenshot to Prompt"),
    ("AI & Chat", "ctrl-alt-k", "ai::TogglePinPrompt", "Toggle Sticky Pinned Prompt Header"),
    ("AI & Chat", "ctrl-alt-a", "ai::ToggleAutoFollow", "Toggle Auto-Follow Transcript Scroll"),
    ("AI & Chat", "ctrl-shift-backspace", "ai::DeleteThreadConfirm", "Delete Active Thread"),
    // Terminal & PTY (12)
    ("Terminal", "ctrl-shift-`", "terminal::NewSession", "Create New Terminal Tab"),
    ("Terminal", "ctrl-f", "terminal::FindInBuffer", "Search Terminal Scrollback"),
    ("Terminal", "enter", "terminal::FindNext", "Jump to Next Terminal Match"),
    ("Terminal", "shift-enter", "terminal::FindPrev", "Jump to Previous Terminal Match"),
    ("Terminal", "ctrl-c", "terminal::SmartCopyOrSigint", "Copy Selection or Send SIGINT"),
    ("Terminal", "ctrl-v", "terminal::PasteClipboard", "Paste Clipboard into PTY"),
    ("Terminal", "shift-drag", "terminal::OverrideTuiMouse", "Force Text Select Inside TUI Apps"),
    ("Terminal", "ctrl-l", "terminal::ClearBuffer", "Clear Terminal Viewport"),
    ("Terminal", "ctrl-d", "terminal::SendEof", "Send EOF to Active Shell"),
    ("Terminal", "up / down", "terminal::AppCursorOrHistory", "Arrows (DECCKM App Mode Aware)"),
    ("Terminal", "ctrl-up", "terminal::ScrollUpLine", "Scroll Terminal History Up"),
    ("Terminal", "ctrl-down", "terminal::ScrollDownLine", "Scroll Terminal History Down"),
    // Git, Fleet & Diff Review (9)
    ("Git & Fleet", "ctrl-alt-g", "git::RefreshStatus", "Refresh Git Repository & Worktrees"),
    ("Git & Fleet", "ctrl-alt-r", "review::OpenFileDiff", "Open Interactive Diff Review View"),
    ("Git & Fleet", "alt-a", "review::AcceptHunk", "Accept Focused Diff Hunk"),
    ("Git & Fleet", "alt-r", "review::RejectHunk", "Reject Focused Diff Hunk"),
    ("Git & Fleet", "alt-n", "review::AddLineNote", "Add Per-Line Review Annotation"),
    ("Git & Fleet", "ctrl-alt-enter", "review::SendNotesToAi", "Send All Review Notes to AI"),
    ("Git & Fleet", "ctrl-alt-f", "fleet::SpawnWorktreeWorker", "Spawn Isolated Fleet Worktree Task"),
    ("Git & Fleet", "ctrl-alt-c", "fleet::ConflictRadar", "Scan Multi-Agent Conflict Radar"),
    ("Git & Fleet", "ctrl-alt-m", "fleet::MergeWorktreeBranch", "Merge Fleet Worktree to Main"),
    // Debug, Dev Mode & Creator (6)
    ("Debug & Dev", "f5", "debug::StartOrContinue", "Start / Continue DAP Debugger"),
    ("Debug & Dev", "f9", "debug::ToggleBreakpoint", "Toggle Line Breakpoint"),
    ("Debug & Dev", "f10", "debug::StepOver", "Debugger Step Over"),
    ("Debug & Dev", "f11", "debug::StepInto", "Debugger Step Into"),
    ("Debug & Dev", "ctrl-shift-f5", "dev::HotRebuildAndRelaunch", "Zero-Latency Dev Rebuild & Relaunch"),
    ("Debug & Dev", "ctrl-alt-q", "mobile::ToggleQrRelay", "Toggle Mobile QR Companion Relay"),
];

fn normalize_keystroke(s: &str) -> String {
    s.trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolves_chords_and_persists_user_overrides() {
        let mut reg = KeymapRegistry::with_defaults();
        assert_eq!(reg.resolve("Ctrl-P"), Some("workspace::QuickOpenFile"));
        assert_eq!(reg.dispatch_keystroke("ctrl-k"), None);
        assert_eq!(
            reg.dispatch_keystroke("ctrl-s").as_deref(),
            Some("workspace::OpenShortcutsSheet")
        );

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("nakroth-keymap-{nanos}.json"));
        reg.bind("ctrl-alt-p", "workspace::QuickOpenFile", None, "Quick Open File");
        reg.save_to(&path).unwrap();

        let mut loaded = KeymapRegistry::with_defaults();
        loaded.load_overrides(&path).unwrap();
        assert_eq!(loaded.resolve("ctrl-alt-p"), Some("workspace::QuickOpenFile"));
        let _ = fs::remove_file(&path);

        let active = loaded.active_cheat_sheet_entries();
        assert!(active.iter().any(|(_, entry)| entry.action == "workspace::QuickOpenFile" && entry.keystroke == "ctrl-alt-p"));
        assert!(!active.iter().any(|(_, entry)| entry.action == "workspace::Quit"));
        let entries = loaded.cheat_sheet_entries();
        assert!(entries.len() >= 145, "expected 145+ shortcuts, got {}", entries.len());
        let quick_open = entries
            .iter()
            .find(|e| e.action == "workspace::QuickOpenFile")
            .unwrap();
        assert_eq!(quick_open.keystroke, "ctrl-alt-p");
    }
}
