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
}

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
    }
}
