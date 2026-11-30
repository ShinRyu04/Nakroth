use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VimMode {
    Normal,
    Insert,
    Visual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VimAction {
    None,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    MoveWordForward,
    MoveWordBack,
    MoveLineStart,
    MoveLineEnd,
    EnterInsert,
    EnterInsertAppend,
    OpenLineBelow,
    EnterVisual,
    EnterNormal,
    DeleteLine,
    YankLine,
    PasteRegister(String),
    DeleteChar,
    Undo,
    PlayMacro(Vec<String>),
}

/// Native Vim & Helix Modal Editing Engine with pending operator buffer & macro recording (Fase 79).
#[derive(Debug, Clone)]
pub struct VimModalEngine {
    pub enabled: bool,
    pub mode: VimMode,
    pub pending_key: Option<char>,
    pub yank_register: String,
    pub recording_macro: Option<char>,
    pub macros: HashMap<char, Vec<String>>,
}

impl Default for VimModalEngine {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: VimMode::Normal,
            pending_key: None,
            yank_register: String::new(),
            recording_macro: None,
            macros: HashMap::new(),
        }
    }
}

impl VimModalEngine {
    pub fn mode_badge(&self) -> &'static str {
        if !self.enabled {
            return "STD";
        }
        match self.mode {
            VimMode::Normal => "NORMAL",
            VimMode::Insert => "INSERT",
            VimMode::Visual => "VISUAL",
        }
    }

    pub fn handle_key(&mut self, key: &str) -> VimAction {
        if !self.enabled {
            return VimAction::None;
        }
        if key == "escape" {
            self.mode = VimMode::Normal;
            self.pending_key = None;
            return VimAction::EnterNormal;
        }
        if self.mode == VimMode::Insert {
            return VimAction::None;
        }
        if let Some(reg) = self.recording_macro {
            if key == "q" {
                self.recording_macro = None;
                return VimAction::None;
            }
            self.macros.entry(reg).or_default().push(key.to_string());
        }

        if let Some(prev) = self.pending_key.take() {
            match (prev, key) {
                ('d', "d") => return VimAction::DeleteLine,
                ('y', "y") => return VimAction::YankLine,
                ('q', k) if k.len() == 1 => {
                    self.recording_macro = k.chars().next();
                    if let Some(r) = self.recording_macro {
                        self.macros.insert(r, Vec::new());
                    }
                    return VimAction::None;
                }
                ('@', k) if k.len() == 1 => {
                    if let Some(r) = k.chars().next() {
                        if let Some(seq) = self.macros.get(&r).cloned() {
                            return VimAction::PlayMacro(seq);
                        }
                    }
                    return VimAction::None;
                }
                _ => {}
            }
        }

        match key {
            "h" => VimAction::MoveLeft,
            "j" => VimAction::MoveDown,
            "k" => VimAction::MoveUp,
            "l" => VimAction::MoveRight,
            "w" => VimAction::MoveWordForward,
            "b" => VimAction::MoveWordBack,
            "0" => VimAction::MoveLineStart,
            "$" => VimAction::MoveLineEnd,
            "i" => {
                self.mode = VimMode::Insert;
                VimAction::EnterInsert
            }
            "a" => {
                self.mode = VimMode::Insert;
                VimAction::EnterInsertAppend
            }
            "o" => {
                self.mode = VimMode::Insert;
                VimAction::OpenLineBelow
            }
            "v" => {
                self.mode = VimMode::Visual;
                VimAction::EnterVisual
            }
            "x" => VimAction::DeleteChar,
            "u" => VimAction::Undo,
            "p" => VimAction::PasteRegister(self.yank_register.clone()),
            "d" => {
                self.pending_key = Some('d');
                VimAction::None
            }
            "y" => {
                self.pending_key = Some('y');
                VimAction::None
            }
            "q" => {
                if self.recording_macro.is_some() {
                    self.recording_macro = None;
                } else {
                    self.pending_key = Some('q');
                }
                VimAction::None
            }
            "@" => {
                self.pending_key = Some('@');
                VimAction::None
            }
            _ => VimAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vim_modal_records_and_plays_back_macros_and_visual_mode() {
        let mut vim = VimModalEngine { enabled: true, ..Default::default() };
        assert_eq!(vim.handle_key("v"), VimAction::EnterVisual);
        assert_eq!(vim.mode, VimMode::Visual);
        assert_eq!(vim.handle_key("escape"), VimAction::EnterNormal);
        assert_eq!(vim.mode, VimMode::Normal);

        assert_eq!(vim.handle_key("q"), VimAction::None);
        assert_eq!(vim.handle_key("a"), VimAction::None);
        assert_eq!(vim.handle_key("w"), VimAction::MoveWordForward);
        assert_eq!(vim.handle_key("x"), VimAction::DeleteChar);
        assert_eq!(vim.handle_key("q"), VimAction::None);

        assert_eq!(vim.handle_key("@"), VimAction::None);
        assert_eq!(
            vim.handle_key("a"),
            VimAction::PlayMacro(vec!["w".to_string(), "x".to_string()])
        );
    }
}
