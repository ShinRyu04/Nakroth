use editor_core::{Selection, TextBuffer, TextEdit};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeSymbol {
    pub row: usize,
    pub label: String,
    pub indent: usize,
}

/// Extracts enclosing declaration scopes (`mod`, `struct`, `enum`, `impl`, `fn`, `class`, `def`)
/// up to `active_row` for both Symbol Breadcrumbs and Sticky Scroll Headers.
pub fn compute_enclosing_scopes(buf: &TextBuffer, active_row: usize) -> Vec<ScopeSymbol> {
    let limit = active_row.min(buf.len_lines().saturating_sub(1));
    let mut stack: Vec<ScopeSymbol> = Vec::new();

    for row in 0..=limit {
        let line = buf.line_text(row);
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();

        // Pop scopes closed at lower or equal indentation
        if trimmed == "}" || trimmed.starts_with("},") || trimmed.starts_with("};") {
            while let Some(top) = stack.last() {
                if top.indent >= indent {
                    stack.pop();
                } else {
                    break;
                }
            }
            continue;
        }

        if let Some(label) = extract_scope_label(trimmed) {
            while let Some(top) = stack.last() {
                if top.indent >= indent {
                    stack.pop();
                } else {
                    break;
                }
            }
            stack.push(ScopeSymbol { row, label, indent });
        }
    }
    stack
}

fn extract_scope_label(trimmed: &str) -> Option<String> {
    let prefixes = [
        "pub async fn ",
        "pub fn ",
        "async fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "impl ",
        "pub mod ",
        "mod ",
        "export class ",
        "class ",
        "export interface ",
        "interface ",
        "def ",
    ];
    for p in prefixes {
        if trimmed.starts_with(p) {
            let header = trimmed
                .split('{')
                .next()
                .unwrap_or(trimmed)
                .trim()
                .to_string();
            return Some(header);
        }
    }
    None
}

pub fn compute_breadcrumbs(rel_path: &str, buf: &TextBuffer, active_row: usize) -> Vec<String> {
    let mut crumbs: Vec<String> = rel_path
        .replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for s in compute_enclosing_scopes(buf, active_row) {
        crumbs.push(s.label);
    }
    crumbs
}

pub fn compute_sticky_headers(buf: &TextBuffer, first_visible_row: usize) -> Vec<ScopeSymbol> {
    let mut scopes = compute_enclosing_scopes(buf, first_visible_row);
    scopes.retain(|s| s.row < first_visible_row);
    if scopes.len() > 3 {
        scopes.drain(0..(scopes.len() - 3));
    }
    scopes
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimapMarkerKind {
    SearchMatch,
    DiagnosticError,
    GitAdded,
}

#[derive(Debug, Clone)]
pub struct MinimapState {
    pub enabled: bool,
    pub width_px: f32,
    pub total_lines: usize,
    pub lens_top_frac: f32,
    pub lens_height_frac: f32,
    pub markers: Vec<(usize, MinimapMarkerKind)>,
}

impl Default for MinimapState {
    fn default() -> Self {
        Self {
            enabled: true,
            width_px: 84.0,
            total_lines: 1,
            lens_top_frac: 0.0,
            lens_height_frac: 1.0,
            markers: Vec::new(),
        }
    }
}

impl MinimapState {
    pub fn update_lens(&mut self, first_row: usize, visible_rows: usize, total_lines: usize) {
        let total = total_lines.max(1) as f32;
        self.total_lines = total_lines.max(1);
        self.lens_top_frac = (first_row as f32 / total).clamp(0.0, 1.0);
        self.lens_height_frac = (visible_rows as f32 / total).clamp(0.04, 1.0);
    }

    pub fn row_from_click_frac(&self, y_frac: f32) -> usize {
        ((y_frac.clamp(0.0, 1.0)) * self.total_lines as f32).floor() as usize
    }
}

#[derive(Debug, Clone, Default)]
pub struct InlineSearchState {
    pub open: bool,
    pub replace_open: bool,
    pub query: String,
    pub replace_text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub matches: Vec<Range<usize>>,
    pub active_idx: usize,
}

impl InlineSearchState {
    fn build_regex(&self) -> Option<Regex> {
        if self.query.is_empty() {
            return None;
        }
        let mut pat = if self.use_regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        if self.whole_word {
            pat = format!(r"\b(?:{pat})\b");
        }
        RegexBuilder::new(&pat)
            .case_insensitive(!self.case_sensitive)
            .build()
            .ok()
    }

    pub fn refresh_matches(&mut self, buf: &TextBuffer) -> usize {
        self.matches.clear();
        let Some(re) = self.build_regex() else {
            self.active_idx = 0;
            return 0;
        };
        let text = buf.rope.to_string();
        for m in re.find_iter(&text) {
            self.matches.push(m.start()..m.end());
        }
        if self.active_idx >= self.matches.len() {
            self.active_idx = 0;
        }
        self.matches.len()
    }

    pub fn next_match(&mut self) -> Option<Range<usize>> {
        if self.matches.is_empty() {
            return None;
        }
        self.active_idx = (self.active_idx + 1) % self.matches.len();
        self.matches.get(self.active_idx).cloned()
    }

    /// Replaces all matches in ONE atomic undo transaction (supporting `$1`, `$2` regex captures).
    pub fn replace_all(&mut self, buf: &mut TextBuffer) -> usize {
        let Some(re) = self.build_regex() else {
            return 0;
        };
        let text = buf.rope.to_string();
        let mut edits = Vec::new();
        for caps in re.captures_iter(&text) {
            let m = caps.get(0).unwrap();
            let replacement = if self.use_regex {
                let mut dst = String::new();
                caps.expand(&self.replace_text, &mut dst);
                dst
            } else {
                self.replace_text.clone()
            };
            edits.push(TextEdit {
                range: m.start()..m.end(),
                new_text: replacement,
            });
        }
        let count = edits.len();
        if count > 0 {
            buf.apply_edits(
                edits,
                vec![Selection::caret(0)],
                vec![Selection::caret(0)],
                false,
            );
            self.refresh_matches(buf);
        }
        count
    }
}
