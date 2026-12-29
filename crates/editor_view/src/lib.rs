pub mod ime;
pub mod overlays;
pub mod wrap;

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
    /// A manual scroll stays put across pane changes until the document or caret changes.
    pub manual_scroll_at: Option<(u64, usize)>,
    pub scroll_offset_x: f32,
    pub viewport_height_px: f32,
    pub line_height_px: f32,
    pub overscan_rows: usize,
}

impl Default for ViewportMetrics {
    fn default() -> Self {
        Self {
            scroll_offset_y: 0.0,
            manual_scroll_at: None,
            scroll_offset_x: 0.0,
            viewport_height_px: 720.0,
            line_height_px: 21.0,
            overscan_rows: 4,
        }
    }
}

impl ViewportMetrics {
    pub fn scroll_manually(&mut self, y: f32, anchor: (u64, usize)) {
        self.scroll_offset_y = y;
        self.manual_scroll_at = Some(anchor);
    }

    pub fn max_vertical_scroll(&self, total_rows: usize) -> f32 {
        self.max_vertical_scroll_with_beyond(total_rows, false)
    }

    pub fn max_vertical_scroll_with_beyond(&self, total_rows: usize, scroll_beyond_last_line: bool) -> f32 {
        let height = if scroll_beyond_last_line { self.viewport_height_px.min(self.line_height_px) }
            else { self.viewport_height_px };
        (total_rows as f32 * self.line_height_px - height).max(0.0)
    }

    pub fn last_top_row(total: usize, visible: usize, beyond: bool) -> usize {
        total.saturating_sub(if beyond { 1 } else { visible.max(1) })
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
    pub extension_tab_size: Option<usize>,
    pub extension_indent_size: Option<usize>,
    pub extension_insert_spaces: Option<bool>,
    pub extension_line_numbers: Option<u8>,
    pub extension_cursor_style: Option<u8>,
    pub folded_starts: HashSet<usize>,
    pub fold_ranges: Vec<FoldRange>,
    pub pending_change_since: Option<std::time::Instant>,
    pub auto_save_since: Option<std::time::Instant>,
    pub pending_format: Option<(u64, u64)>,
    pub git_gutter: HashMap<usize, GutterDiffKind>,
    pub breakpoints: HashSet<usize>,
    wrap_cache: HashMap<usize, Vec<String>>,
    longest_line_cache: std::cell::Cell<Option<(u64, usize, usize)>>,
    visual_layout: std::cell::RefCell<Option<(u64, wrap::Layout)>>,
}

// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/editor/auto_closing.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
const AUTO_CLOSE_BEFORE_QUOTES: &str = ";:.,=}])> \n\t";
const AUTO_CLOSE_BEFORE_BRACKETS: &str = "'\"`;:.,=}])> \n\t";

const WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

impl EditorViewState {
    pub fn tab_width(&self, default: usize) -> usize { self.extension_tab_size.unwrap_or(default).clamp(1,8) }
    pub fn indent_width(&self, default: usize) -> usize { self.extension_indent_size.unwrap_or_else(|| self.tab_width(default)) }
    pub fn show_line_numbers(&self, default: bool) -> bool { self.extension_line_numbers.map_or(default, |n| n != 0) }

    pub fn word_boundary(&self, head: usize, right: bool) -> usize {
        let rope = &self.buffer.rope;
        let mut pos = rope.byte_to_char(head.min(rope.len_bytes()));
        let mut group = None;
        while if right { pos < rope.len_chars() } else { pos > 0 } {
            let ch = rope.char(if right { pos } else { pos - 1 });
            let separator = WORD_SEPARATORS.contains(ch);
            if ch.is_whitespace() {
                if group.is_some() { break; }
            } else if group.is_some_and(|is_separator| is_separator != separator) {
                break;
            } else {
                group = Some(separator);
            }
            if right { pos += 1; } else { pos -= 1; }
        }
        rope.char_to_byte(pos)
    }

    pub fn should_auto_close(&self, head: usize, typed: &str) -> bool {
        self.should_auto_close_before(head, typed, None)
    }

    pub fn should_auto_close_before(&self, head: usize, typed: &str, before: Option<&str>) -> bool {
        if self.selections.first().is_some_and(|s| !s.is_empty()) { return true; }
        let rope = &self.buffer.rope;
        let at = rope.byte_to_char(head.min(rope.len_bytes()));
        let quote = matches!(typed, "'" | "\"");
        if quote && at > 0 {
            let previous = rope.char(at - 1);
            if previous == '\\' || (!previous.is_whitespace() && !WORD_SEPARATORS.contains(previous)) {
                return false;
            }
        }
        let allowed = if quote { AUTO_CLOSE_BEFORE_QUOTES } else { AUTO_CLOSE_BEFORE_BRACKETS };
        at == rope.len_chars() || before.unwrap_or(allowed).contains(rope.char(at))
    }

    pub fn indent_selection(&mut self, unit: &str, outdent: bool) -> bool {
        let mut rows = std::collections::BTreeSet::new();
        for selection in &self.selections {
            let range = selection.range();
            let start = self.buffer.byte_to_point(range.start).row;
            let end = self.buffer.byte_to_point(range.end);
            let last = if end.column == 0 && end.row > start { end.row - 1 } else { end.row };
            rows.extend(start..=last);
        }
        let mut edits = Vec::new();
        let mut after = self.selections.clone();
        for row in rows.into_iter().rev() {
            let start = self.buffer.rope.line_to_byte(row);
            let removed = if outdent {
                let line = self.buffer.rope.line(row);
                let count = if line.chars().next() == Some('\t') { 1 } else {
                    line.chars().take(self.indent_width(self.tab_size)).take_while(|c| *c == ' ').count()
                };
                if count == 0 { continue; }
                count
            } else { 0 };
            let inserted = if outdent { "" } else { unit };
            for s in &mut after {
                for pos in [&mut s.anchor, &mut s.head] {
                    if *pos >= start { *pos = (*pos - start).saturating_sub(removed) + start + inserted.len(); }
                }
            }
            edits.push(editor_core::TextEdit { range: start..start + removed, new_text: inserted.to_string() });
        }
        if !self.buffer.apply_edits(edits, self.selections.clone(), after.clone(), false) { return false; }
        self.selections = after;
        true
    }
    pub fn accept_format(&mut self, request: u64) -> bool {
        let Some((id, version)) = self.pending_format else { return false };
        if id != request { return false; }
        self.pending_format = None;
        !self.buffer.read_only && !self.buffer.is_dirty() && self.buffer.version == version
    }

    pub fn schedule_save(&mut self) {
        self.pending_format = None;
        let now = std::time::Instant::now();
        self.pending_change_since = Some(now);
        self.auto_save_since = Some(now);
    }

    pub fn take_due_save(&mut self, delay_ms: u64, now: std::time::Instant) -> bool {
        if delay_ms == 0 { self.auto_save_since = None; return false; }
        if self.auto_save_since.is_some_and(|t| now.saturating_duration_since(t) >= std::time::Duration::from_millis(delay_ms)) {
            self.auto_save_since = None;
            return !self.buffer.read_only;
        }
        false
    }

    pub fn new(buffer: TextBuffer) -> Self {
        let mut s = Self {
            buffer,
            selections: vec![Selection::caret(0)],
            viewport: ViewportMetrics::default(),
            soft_wrap: false,
            wrap_columns: 100,
            tab_size: 4,
            extension_tab_size: None,
            extension_indent_size: None,
            extension_insert_spaces: None,
            extension_line_numbers: None,
            extension_cursor_style: None,
            folded_starts: HashSet::new(),
            fold_ranges: Vec::new(),
            pending_change_since: None,
            auto_save_since: None,
            pending_format: None,
            git_gutter: HashMap::new(),
            breakpoints: HashSet::new(),
            wrap_cache: HashMap::new(),
            longest_line_cache: std::cell::Cell::new(None),
            visual_layout: Default::default(),
        };
        s.recompute_basic_folds();
        s
    }

    pub fn from_text(id: u64, text: &str) -> Self {
        Self::new(TextBuffer::from_str(BufferId(id), text))
    }

    pub fn invalidate_horizontal_extent(&mut self) {
        self.longest_line_cache.set(None);
        self.visual_layout.borrow_mut().take();
    }

    pub fn layout_for(&self, cols: usize, tab: usize) -> wrap::Layout {
        let mut cache = self.visual_layout.borrow_mut();
        if let Some((version,layout)) = cache.as_ref() {
            if *version == self.buffer.version && layout.cols == cols && layout.tab == tab {
                return layout.clone();
            }
        }
        let layout = wrap::Layout::new(&self.buffer,cols,tab);
        *cache = Some((self.buffer.version, layout.clone()));
        layout
    }

    pub fn longest_line_columns(&self) -> usize { self.longest_with_tabs(self.tab_size) }

    pub fn longest_with_tabs(&self, tab: usize) -> usize {
        if let Some((version, size, columns)) = self.longest_line_cache.get() {
            if size == tab && version == self.buffer.version { return columns; }
            if size == tab && self.pending_change_since.is_some() {
                return columns.max(wrap::display_width(&self.buffer.line_text(self.active_point().row),tab));
            }
        }
        let columns = self.buffer.rope.lines().map(|line| {
            if let Some(s) = line.as_str() { wrap::display_width(s.trim_end_matches('\n'),tab) }
            else { wrap::display_width(line.to_string().trim_end_matches('\n'),tab) }
        }).max().unwrap_or(0);
        self.longest_line_cache.set(Some((self.buffer.version, tab, columns)));
        columns
    }

    pub fn scroll_anchor(&self) -> (u64, usize) {
        (self.buffer.version, self.selections.first().map_or(0, |s| s.head))
    }

    pub fn active_point(&self) -> Point {
        let head = self.selections.first().map(|s| s.head).unwrap_or(0);
        self.buffer.byte_to_point(head)
    }

    pub fn newline_at(&self, offset: usize, unit: &str) -> (String, usize) {
        let point = self.buffer.byte_to_point(offset);
        let line = self.buffer.line_text(point.row);
        let (before, after) = line.split_at(point.column);
        let indent = &before[..before.len() - before.trim_start_matches([' ', '\t']).len()];
        let mut text = format!("\n{indent}");
        let closer = match before.trim_end().chars().next_back() {
            Some('{') => '}',
            Some('[') => ']',
            Some('(') => ')',
            _ => return (text, offset + 1 + indent.len()),
        };
        text.push_str(unit);
        let caret = offset + text.len();
        if after.starts_with(closer) {
            text.push('\n');
            text.push_str(indent);
        }
        (text, caret)
    }

    pub fn has_wrap_cache(&self) -> bool {
        !self.wrap_cache.is_empty()
    }

    pub fn cached_wrapped_ranges(&self, row: usize) -> Option<Vec<std::ops::Range<usize>>> {
        self.wrap_cache.get(&row).map(|segments| {
            let mut ranges = Vec::with_capacity(segments.len());
            let mut start = 0usize;
            for seg in segments {
                let end = start + seg.len();
                ranges.push(start..end);
                start = end;
            }
            ranges
        })
    }

    pub fn set_cached_wrapped_ranges(&mut self, row: usize, ranges: Vec<std::ops::Range<usize>>) {
        let text = self.buffer.line_text(row);
        self.wrap_cache.insert(row, ranges.into_iter().map(|r| text[r].to_string()).collect());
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
        self.wrap_cache.clear();
        for (row, line) in self.buffer.rope.lines().take(50_000).enumerate() {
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
        let line = self.buffer.line_text(row);
        let wrapper = wrap::LineWrapper::with_tab(&line,self.wrap_columns,self.tab_size);
        wrapper.wrap_ranges().iter().map(|range| line[range.clone()].to_string()).collect()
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
    fn format_response_must_match_the_last_saved_snapshot() {
        let mut ed = EditorViewState::new(editor_core::TextBuffer::from_str(editor_core::BufferId(1), "test"));
        ed.pending_format = Some((4, 0));
        assert!(!ed.accept_format(3));
        assert!(ed.accept_format(4));
        assert!(!ed.accept_format(4));
        ed.pending_format = Some((5, 0));
        ed.buffer.version += 1;
        assert!(!ed.accept_format(5));
    }

    #[test]
    fn auto_save_deadlines_follow_each_edited_buffer() {
        let mut first = EditorViewState::new(editor_core::TextBuffer::from_str(editor_core::BufferId(1), "first"));
        let mut second = EditorViewState::new(editor_core::TextBuffer::from_str(editor_core::BufferId(2), "second"));
        first.schedule_save();
        let now = first.auto_save_since.unwrap();
        let deadline = now + std::time::Duration::from_millis(100);
        second.auto_save_since = Some(deadline);
        assert!(!second.take_due_save(100, deadline));
        assert!(first.take_due_save(100, deadline));
        assert!(!first.take_due_save(100, deadline));
        assert!(!second.take_due_save(0, deadline));
        assert!(second.auto_save_since.is_none());
    }

    #[test]
    fn scroll_limits_keep_the_last_line_at_the_bottom_and_allow_wide_lines() {
        let viewport = ViewportMetrics { viewport_height_px: 200.0, line_height_px: 20.0, ..Default::default() };
        assert_eq!(viewport.max_vertical_scroll(4), 0.0);
        for n in [0, 1, 4, 10, 68] {
            for beyond in [false, true] {
                let row = ViewportMetrics::last_top_row(n, 10, beyond);
                assert_eq!(viewport.max_vertical_scroll_with_beyond(n, beyond), row as f32 * 20.0);
            }
        }
        assert_eq!(viewport.max_vertical_scroll(68), 1160.0);
        assert_eq!(ViewportMetrics::max_horizontal_scroll(300, 8.0, 400.0), 2016.0);
        assert_eq!(ViewportMetrics::max_horizontal_scroll(20, 8.0, 400.0), 0.0);
    }

    #[test]
    fn scrollbar_reuses_width_during_typing_then_remeasures() {
        let mut ed = EditorViewState::from_text(2, "abc\nlonger");
        assert_eq!(ed.longest_line_columns(), 6);
        ed.pending_change_since = Some(std::time::Instant::now());
        ed.buffer.apply_edits(vec![editor_core::TextEdit { range: 4..10, new_text: "x".into() }], vec![], vec![], false);
        assert_eq!(ed.longest_line_columns(), 6);
        ed.pending_change_since = None;
        assert_eq!(ed.longest_line_columns(), 3);
    }

    #[test]
    fn horizontal_extent_tracks_long_lines_outside_the_visible_rows_and_edits() {
        let mut state = EditorViewState::from_text(11, &format!("short\n{}\n", "x".repeat(300)));
        assert_eq!(state.longest_line_columns(), 300);
        let before = vec![Selection::caret(0)];
        let replacement = editor_core::TextEdit { range: 6..306, new_text: "tiny".into() };
        assert!(state.buffer.apply_edits(vec![replacement], before.clone(), before, false));
        assert_eq!(state.longest_line_columns(), "short".chars().count());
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
    fn word_boundaries_and_pairs_respect_code_tokens() {
        let ed = EditorViewState::from_text(3, "café.foo bar");
        assert_eq!(ed.word_boundary(0, true), 5);
        assert_eq!(ed.word_boundary(9, false), 6);
        assert!(!ed.should_auto_close(0, "("));
        assert!(!ed.should_auto_close(5, "'"));
        assert!(ed.should_auto_close(5, "("));
        assert!(ed.should_auto_close(9, "["));
    }

    #[test]
    fn outdent_respects_indent_size_without_changing_tab_width() {
        let original = "    α\n\tb\nc";
        let mut ed = EditorViewState::from_text(3, original);
        ed.extension_tab_size = Some(8);
        ed.extension_indent_size = Some(2);
        ed.tab_size = ed.tab_width(4);
        ed.selections = vec![Selection { anchor: 10, head: 0, goal_column: None }];
        assert!(ed.indent_selection("\t", true));
        assert_eq!(ed.buffer.rope.to_string(), "  α\nb\nc");
        assert_eq!(ed.tab_size, 8);
        assert_eq!((ed.selections[0].anchor, ed.selections[0].head), (7, 0));
        ed.buffer.undo();
        assert_eq!(ed.buffer.rope.to_string(), original);
        ed.buffer.redo();
        assert_eq!(ed.buffer.rope.to_string(), "  α\nb\nc");
        assert_eq!(ed.tab_size, 8);
    }

    #[test]
    fn block_indent_preserves_selection_and_undo() {
        let mut ed = EditorViewState::from_text(3, "α\nb\nc");
        ed.selections = vec![Selection { anchor: 5, head: 0, goal_column: None }];
        ed.tab_size = 2;
        assert!(ed.indent_selection("  ", false));
        assert_eq!(ed.buffer.rope.to_string(), "  α\n  b\nc");
        assert!(ed.indent_selection("  ", true));
        assert_eq!(ed.buffer.rope.to_string(), "α\nb\nc");
        assert_eq!(ed.selections[0].range(), 0..5);
        ed.buffer.undo();
        assert_eq!(ed.buffer.rope.to_string(), "  α\n  b\nc");
    }

    #[test]
    fn enter_preserves_indent_and_expands_pairs() {
        let ed = EditorViewState::from_text(1, "  {}\n\tfoo");
        assert_eq!(ed.newline_at(3, "  "), ("\n    \n  ".into(), 8));
        assert_eq!(ed.newline_at(9, "\t"), ("\n\t".into(), 11));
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
