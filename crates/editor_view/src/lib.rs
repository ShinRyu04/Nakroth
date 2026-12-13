pub mod ime;
pub mod overlays;

use editor_core::{BufferId, Point, Selection, TextBuffer};
use gpui::{div, img, prelude::*, px, Div, Rgba};
use std::collections::{HashMap, HashSet};
use theme_core::{NakrothTheme, ProjectColorPalette};
use ui::{h_flex, kbd_badge, v_flex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GutterDiffKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldRange {
    pub start_row: usize,
    pub end_row: usize,
}

#[derive(Debug, Clone)]
pub struct ViewportMetrics {
    pub scroll_offset_y: f32,
    pub scroll_offset_x: f32,
    pub viewport_height_px: f32,
    pub line_height_px: f32,
    pub overscan_rows: usize,
}

impl Default for ViewportMetrics {
    fn default() -> Self {
        Self {
            scroll_offset_y: 0.0,
            scroll_offset_x: 0.0,
            viewport_height_px: 720.0,
            line_height_px: 21.0,
            overscan_rows: 4,
        }
    }
}

impl ViewportMetrics {
    pub fn max_vertical_scroll(&self, total_rows: usize) -> f32 {
        (total_rows as f32 * self.line_height_px - self.viewport_height_px).max(0.0)
    }

    pub fn max_horizontal_scroll(columns: usize, char_width: f32, viewport_width: f32) -> f32 {
        (columns as f32 * char_width + 16.0 - viewport_width).max(0.0)
    }

    pub fn visible_row_range(&self, total_rows: usize) -> std::ops::Range<usize> {
        if total_rows == 0 {
            return 0..0;
        }
        let first_raw = (self.scroll_offset_y.max(0.0) / self.line_height_px).floor() as usize;
        let visible_count = (self.viewport_height_px / self.line_height_px).ceil() as usize + 1;
        let start = first_raw.saturating_sub(self.overscan_rows);
        let end = (first_raw + visible_count + self.overscan_rows).min(total_rows);
        start..end
    }
}

pub struct EditorViewState {
    pub buffer: TextBuffer,
    pub selections: Vec<Selection>,
    pub viewport: ViewportMetrics,
    pub soft_wrap: bool,
    pub wrap_columns: usize,
    pub tab_size: usize,
    pub folded_starts: HashSet<usize>,
    pub fold_ranges: Vec<FoldRange>,
    pub git_gutter: HashMap<usize, GutterDiffKind>,
    pub breakpoints: HashSet<usize>,
    wrap_cache: HashMap<usize, Vec<String>>,
    longest_line_cache: Option<(u64, usize)>,
}

impl EditorViewState {
    pub fn new(buffer: TextBuffer) -> Self {
        let mut s = Self {
            buffer,
            selections: vec![Selection::caret(0)],
            viewport: ViewportMetrics::default(),
            soft_wrap: false,
            wrap_columns: 100,
            tab_size: 4,
            folded_starts: HashSet::new(),
            fold_ranges: Vec::new(),
            git_gutter: HashMap::new(),
            breakpoints: HashSet::new(),
            wrap_cache: HashMap::new(),
            longest_line_cache: None,
        };
        s.recompute_basic_folds();
        s
    }

    pub fn from_text(id: u64, text: &str) -> Self {
        Self::new(TextBuffer::from_str(BufferId(id), text))
    }

    pub fn invalidate_horizontal_extent(&mut self) {
        self.longest_line_cache = None;
    }

    pub fn longest_line_columns(&mut self) -> usize {
        if let Some((version, columns)) = self.longest_line_cache {
            if version == self.buffer.version {
                return columns;
            }
        }
        let columns = self.buffer.rope.lines()
            .map(|line| line.to_string().trim_end_matches(['\r', '\n']).chars().count())
            .max()
            .unwrap_or(0);
        self.longest_line_cache = Some((self.buffer.version, columns));
        columns
    }

    pub fn active_point(&self) -> Point {
        let head = self.selections.first().map(|s| s.head).unwrap_or(0);
        self.buffer.byte_to_point(head)
    }

    pub fn toggle_soft_wrap(&mut self) {
        self.soft_wrap = !self.soft_wrap;
        self.wrap_cache.clear();
    }

    pub fn toggle_fold(&mut self, start_row: usize) -> bool {
        if !self.fold_ranges.iter().any(|r| r.start_row == start_row) {
            return false;
        }
        if !self.folded_starts.remove(&start_row) {
            self.folded_starts.insert(start_row);
        }
        true
    }

    pub fn is_row_hidden_by_fold(&self, row: usize) -> bool {
        for r in &self.fold_ranges {
            if self.folded_starts.contains(&r.start_row) && row > r.start_row && row <= r.end_row {
                return true;
            }
        }
        false
    }

    pub fn recompute_basic_folds(&mut self) {
        self.fold_ranges.clear();
        let mut stack: Vec<usize> = Vec::new();
        let max_scan = self.buffer.len_lines().min(50_000);
        for row in 0..max_scan {
            let line = self.buffer.line_text(row);
            for ch in line.chars() {
                if ch == '{' {
                    stack.push(row);
                } else if ch == '}' {
                    if let Some(start) = stack.pop() {
                        if row > start {
                            self.fold_ranges.push(FoldRange {
                                start_row: start,
                                end_row: row,
                            });
                        }
                    }
                }
            }
        }
        self.fold_ranges.sort_by_key(|r| r.start_row);
    }

    pub fn wrapped_segments(&mut self, row: usize) -> Vec<String> {
        if !self.soft_wrap {
            return vec![self.buffer.line_text(row)];
        }
        if let Some(cached) = self.wrap_cache.get(&row) {
            return cached.clone();
        }
        let line = self.buffer.line_text(row);
        let max_cols = self.wrap_columns.max(20);
        let mut parts = Vec::new();
        let mut current = String::new();
        for word in line.split_inclusive(' ') {
            if !current.is_empty() && current.chars().count() + word.chars().count() > max_cols {
                parts.push(std::mem::take(&mut current));
            }
            current.push_str(word);
        }
        if !current.is_empty() || parts.is_empty() {
            parts.push(current);
        }
        self.wrap_cache.insert(row, parts.clone());
        parts
    }

    pub fn gutter_width_px(&self) -> f32 {
        let digits = self.buffer.len_lines().max(1).to_string().len() as f32;
        (36.0 + digits * 8.0).max(48.0)
    }

    /// Virtualized GPUI renderer: strictly renders only rows in `visible_row_range`.
    pub fn render_viewport(&mut self, theme: &NakrothTheme, palette: ProjectColorPalette) -> Div {
        let total_lines = self.buffer.len_lines();
        let range = self.viewport.visible_row_range(total_lines);
        let active_row = self.active_point().row;
        let gutter_w = self.gutter_width_px();
        let line_h = self.viewport.line_height_px.round();

        let mut rows_col = v_flex().flex_1().size_full().bg(theme.bg_editor);
        for row in range {
            if self.is_row_hidden_by_fold(row) {
                continue;
            }
            let is_active = row == active_row;
            let row_bg = if is_active {
                Rgba {
                    a: 0.06,
                    ..palette.primary
                }
            } else {
                theme.bg_editor
            };
            let diff_color = match self.git_gutter.get(&row) {
                Some(GutterDiffKind::Added) => theme.accent_emerald,
                Some(GutterDiffKind::Modified) => theme.accent_secondary,
                Some(GutterDiffKind::Deleted) => theme.accent_danger,
                None => Rgba {
                    a: 0.0,
                    ..theme.bg_editor
                },
            };
            let folded_badge = if self.folded_starts.contains(&row) {
                " ⋯"
            } else {
                ""
            };
            let line_content = format!("{}{}", self.buffer.line_text(row), folded_badge);

            rows_col = rows_col.child(
                h_flex()
                    .h(px(line_h))
                    .w_full()
                    .bg(row_bg)
                    .child(
                        // 2px active line indicator on left gutter edge
                        div()
                            .w(px(2.0))
                            .h_full()
                            .bg(if is_active {
                                palette.primary
                            } else {
                                Rgba { a: 0.0, ..theme.bg_editor }
                            }),
                    )
                    .child(
                        // Line number
                        h_flex()
                            .w(px(gutter_w - 8.0))
                            .pr(px(8.0))
                            .justify_end()
                            .text_size(px(12.0))
                            .text_color(if is_active {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .child(format!("{}", row + 1)),
                    )
                    .child(
                        // 3px Git diff gutter strip
                        div().w(px(3.0)).h_full().bg(diff_color),
                    )
                    .child(
                        div()
                            .flex_1()
                            .pl(px(10.0))
                            .text_size(px(13.5))
                            .text_color(theme.text_primary)
                            .child(line_content),
                    ),
            );
        }
        rows_col
    }
}

pub fn render_empty_editor_watermark(theme: &NakrothTheme) -> Div {
    v_flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .bg(theme.bg_editor)
        .child(img("icon/nakroth.png").w(px(96.0)).h(px(96.0)))
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_secondary)
                .child("nakroth — Judgment's Blade for AI coding agents"),
        )
        .child(
            v_flex()
                .mt(px(6.0))
                .gap(px(6.0))
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(kbd_badge("Ctrl+O", theme))
                        .child(div().text_size(px(12.0)).text_color(theme.text_muted).child("Open a project / worktree")),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(kbd_badge("Ctrl+P", theme))
                        .child(div().text_size(px(12.0)).text_color(theme.text_muted).child("Open a file")),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(kbd_badge("Ctrl+Shift+A", theme))
                        .child(div().text_size(px(12.0)).text_color(theme.text_muted).child("Start an AI thread (default agent)")),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(kbd_badge("Ctrl+Shift+P", theme))
                        .child(div().text_size(px(12.0)).text_color(theme.text_muted).child("All commands")),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_limits_keep_the_last_line_at_the_bottom_and_allow_wide_lines() {
        let viewport = ViewportMetrics { viewport_height_px: 200.0, line_height_px: 20.0, ..Default::default() };
        assert_eq!(viewport.max_vertical_scroll(4), 0.0);
        assert_eq!(viewport.max_vertical_scroll(68), 1160.0);
        assert_eq!(ViewportMetrics::max_horizontal_scroll(300, 8.0, 400.0), 2016.0);
        assert_eq!(ViewportMetrics::max_horizontal_scroll(20, 8.0, 400.0), 0.0);
    }

    #[test]
    fn horizontal_extent_tracks_long_lines_outside_the_visible_rows_and_edits() {
        let mut state = EditorViewState::from_text(11, &format!("short\n{}\n", "x".repeat(300)));
        assert_eq!(state.longest_line_columns(), 300);
        let before = vec![Selection::caret(0)];
        let replacement = editor_core::TextEdit { range: 6..306, new_text: "tiny".into() };
        assert!(state.buffer.apply_edits(vec![replacement], before.clone(), before, false));
        assert_eq!(state.longest_line_columns(), 6);
    }

    #[test]
    fn virtualized_range_bounds_100k_line_file_to_viewport_plus_overscan() {
        let mut vm = ViewportMetrics::default();
        vm.scroll_offset_y = 21.0 * 50_000.0;
        let range = vm.visible_row_range(100_000);
        assert!(range.len() <= 50, "only visible + overscan rows should render");
        assert!(range.start >= 49_996 && range.end <= 50_050);
    }

    #[test]
    fn soft_wrap_and_code_folding_work() {
        let src = "fn main() {\n    println!(\"hello world from nakroth\");\n}\n";
        let mut st = EditorViewState::from_text(1, src);
        assert!(!st.fold_ranges.is_empty());
        assert!(st.toggle_fold(0));
        assert!(st.is_row_hidden_by_fold(1));
        assert!(!st.is_row_hidden_by_fold(0));

        st.wrap_columns = 20;
        st.toggle_soft_wrap();
        assert!(st.wrapped_segments(1).len() >= 2);
    }

    #[test]
    fn ime_composition_handles_cjk_and_emoji_utf8_safely() {
        let mut buf = TextBuffer::from_str(BufferId(9), "hello ");
        let mut ime = ime::ImeCompositionState {
            marked_range: None,
            selected_range: 6..6,
        };
        ime.replace_and_mark(&mut buf, None, "にほん");
        let end = ime.commit_text(&mut buf, "日本語🔥");
        assert_eq!(buf.rope.to_string(), "hello 日本語🔥");
        assert_eq!(end, buf.len_bytes());
    }

    #[test]
    fn breadcrumbs_sticky_scroll_minimap_and_regex_replace_all_work() {
        let src = "impl Nakroth {\n    pub fn slash() {\n        let a = 1;\n        let b = 2;\n    }\n    pub fn strike() {}\n}\n";
        let mut buf = TextBuffer::from_str(BufferId(10), src);
        let crumbs = overlays::compute_breadcrumbs("crates/app/src/main.rs", &buf, 3);
        assert!(crumbs.iter().any(|c| c.contains("impl Nakroth")));
        assert!(crumbs.iter().any(|c| c.contains("pub fn slash")));

        let sticky = overlays::compute_sticky_headers(&buf, 3);
        assert_eq!(sticky.len(), 2);

        let mut mm = overlays::MinimapState::default();
        mm.update_lens(50, 20, 200);
        assert!((mm.lens_top_frac - 0.25).abs() < 0.01);

        let mut search = overlays::InlineSearchState {
            query: r"pub fn (\w+)".to_string(),
            replace_text: "fn fast_$1".to_string(),
            use_regex: true,
            ..Default::default()
        };
        assert_eq!(search.refresh_matches(&buf), 2);
        assert_eq!(search.replace_all(&mut buf), 2);
        assert!(buf.rope.to_string().contains("fn fast_slash"));
        assert!(buf.rope.to_string().contains("fn fast_strike"));
        // Single Ctrl+Z reverts both regex replacements atomically
        assert!(buf.undo().is_some());
        assert_eq!(buf.rope.to_string(), src);
    }
}
