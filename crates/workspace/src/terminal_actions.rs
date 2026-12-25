use crate::{InputTarget, NakrothRootWindow, OpenDocumentKind, v113_features::TerminalLinkTarget};
use gpui::{Context, KeyDownEvent};
use std::path::Path;

pub(super) fn thumb(rows: usize, history: usize, offset: usize) -> (f32, f32) {
    let size = (rows as f32 / (rows + history).max(1) as f32).clamp(0.09, 1.0);
    let position = history.saturating_sub(offset) as f32 / history.max(1) as f32;
    (position * (1.0 - size), size)
}

pub(super) fn quick_fix(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    let first = words.next()?;
    let second = words.next()?;
    if words.next().is_some() { return None; }
    let corrected = match (first, second) {
        ("git", "statsu" | "stauts" | "staus" | "satus") => "git status",
        ("git", "comit" | "commmit") => "git commit",
        ("cargo", "biuld" | "buidl") => "cargo build",
        ("cargo", "chek" | "chcek") => "cargo check",
        ("npm", "instal" | "isntall") => "npm install",
        _ => return None,
    };
    Some(corrected.to_owned())
}

impl NakrothRootWindow {
    pub(super) fn clear_terminal_overlays(&mut self) {
        self.terminal_search_open = false;
        self.terminal_search_refresh = None;
        self.terminal_search_query.clear();
        self.terminal_matches.clear();
        self.terminal_search_match_idx = 0;
        self.terminal_suggestions.clear();
        self.terminal_drag = None;
    }

    pub(super) fn refresh_terminal_find(&mut self, reveal: bool) {
        self.terminal_search_refresh = None;
        let pty = if self.terminal_split_focused { &mut self.split_interactive_pty } else { &mut self.interactive_pty };
        self.terminal_matches = pty.as_mut().map(|p| p.find_rows(&self.terminal_search_query)).unwrap_or_default();
        self.terminal_search_match_idx = self.terminal_search_match_idx.min(self.terminal_matches.len().saturating_sub(1));
        if reveal { self.select_terminal_match(0); }
    }

    pub(super) fn select_terminal_match(&mut self, step: isize) {
        let count = self.terminal_matches.len();
        if count == 0 { return; }
        let i = (self.terminal_search_match_idx as isize + step).rem_euclid(count as isize) as usize;
        self.terminal_search_match_idx = i;
        let pty = if self.terminal_split_focused { &mut self.split_interactive_pty } else { &mut self.interactive_pty };
        if let Some(p) = pty { p.reveal_row(self.terminal_matches[i]); }
    }

    pub(super) fn drag_terminal_scrollbar(&mut self, split: bool, y: f32, grab: f32) {
        let bounds = if split { self.split_term_bounds.get() } else { self.primary_term_bounds.get() };
        let target = if split { &mut self.split_interactive_pty } else { &mut self.interactive_pty };
        if let (Some(bounds), Some(p)) = (bounds, target) {
            let height = f32::from(bounds.size.height).max(1.0);
            let total = p.history_len();
            let (_, size) = thumb(p.size().1 as usize, total, p.scrollback());
            let top = (y - f32::from(bounds.origin.y)) / height - grab;
            let fraction = (top / (1.0 - size).max(f32::EPSILON)).clamp(0.0, 1.0);
            p.set_scrollback(((1.0 - fraction) * total as f32).round() as usize);
        }
    }

    pub(super) fn terminal_overlay_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        if ctrl && key == "f" {
            let open = !self.terminal_search_open;
            self.clear_terminal_overlays();
            self.terminal_search_open = open;
            return true;
        }
        if self.terminal_search_open {
            match key {
                "escape" => self.clear_terminal_overlays(),
                "enter" | "f3" => self.select_terminal_match(if shift { -1 } else { 1 }),
                _ => {
                    if key == "backspace" { self.terminal_search_query.pop(); }
                    else if ctrl && key == "v" {
                        if let Some(s) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            self.terminal_search_query.extend(s.chars().filter(|c| !c.is_control()).take(512));
                        }
                    } else if !ctrl && !ks.modifiers.alt {
                        if let Some(s) = crate::v112_features::resolve_typed_char(key, ks.key_char.as_deref(), shift) {
                            self.terminal_search_query.push_str(&s);
                        }
                    }
                    self.terminal_search_match_idx = 0;
                    self.refresh_terminal_find(true);
                }
            }
            return true;
        }
        if ctrl && matches!(key, "space" | " ") {
            let pty = if self.terminal_split_focused { &self.split_interactive_pty } else { &self.interactive_pty };
            self.terminal_suggestions = pty.as_ref().map(|p| p.suggestions()).unwrap_or_default();
            self.terminal_suggestion_idx = 0;
            return !self.terminal_suggestions.is_empty();
        }
        let n = self.terminal_suggestions.len();
        if n == 0 { return false; }
        match key {
            "up" => self.terminal_suggestion_idx = (self.terminal_suggestion_idx + n - 1) % n,
            "down" => self.terminal_suggestion_idx = (self.terminal_suggestion_idx + 1) % n,
            "enter" | "tab" => {
                let text = self.terminal_suggestions[self.terminal_suggestion_idx].clone();
                self.insert_terminal_suggestion(self.terminal_split_focused, &text);
            }
            "escape" => self.terminal_suggestions.clear(),
            _ => { self.terminal_suggestions.clear(); return false; }
        }
        true
    }

    pub(super) fn insert_terminal_suggestion(&mut self, split: bool, text: &str) {
        self.terminal_suggestions.clear();
        let pty = if split { &mut self.split_interactive_pty } else { &mut self.interactive_pty };
        if let Some(p) = pty {
            let Some(prefix) = p.prompt_prefix() else { return };
            let Some(suffix) = text.strip_prefix(&prefix) else { return };
            if !suffix.is_empty() && !suffix.chars().any(char::is_control) {
                if let Err(e) = p.write_paste(suffix) { self.settings_status_toast = e.to_string(); }
                self.input_target = InputTarget::TerminalInput;
                self.terminal_split_focused = split;
            }
        }
    }

    pub(super) fn follow_terminal_link(&mut self, split: bool, target: TerminalLinkTarget, cx: &mut Context<Self>) {
        match target {
            TerminalLinkTarget::Url(url) => cx.open_url(&url),
            TerminalLinkTarget::FileLineCol { path, line, col } => {
                let pty = if split { &self.split_interactive_pty } else { &self.interactive_pty };
                let root = pty.as_ref().and_then(|p| p.osc_cwd.as_deref()).filter(|d| Path::new(d).is_absolute()).unwrap_or(&self.project_path);
                let full = Path::new(root).join(path);
                if !full.is_file() { self.settings_status_toast = "Terminal link target not found".into(); return; }
                self.open_path_in_editor(full, Some(line));
                if let (Some(idx), Some(column)) = (self.active_tab_idx, col) {
                    if let OpenDocumentKind::Code(ed) = &self.open_tabs[idx].kind {
                        let r = line.saturating_sub(1).min(ed.buffer.len_lines().saturating_sub(1));
                        let text = ed.buffer.line_text(r);
                        let byte = text.char_indices().nth(column.saturating_sub(1)).map_or(text.len(), |(b,_)| b);
                        self.move_editor_cursor_to_point(r, byte);
                    }
                }
                self.input_target = InputTarget::Editor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumb_tracks_actual_history_and_quick_fixes_do_not_run_commands() {
        assert_eq!(thumb(10, 10, 10), (0.0, 0.5));
        assert_eq!(thumb(10, 10, 0), (0.5, 0.5));
        assert_eq!(thumb(10, 0, 0), (0.0, 1.0));
        assert_eq!(quick_fix("git statsu").as_deref(), Some("git status"));
        assert!(quick_fix("git statsu; echo bad").is_none());
    }
}
