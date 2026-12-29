use editor_core::TextBuffer;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use std::sync::Arc;
use std::ops::Range;

#[derive(Debug, Clone)]
pub struct LineWrapper {
    line: String,
    max_cols: usize,
    tab: usize,
    ranges: Vec<Range<usize>>,
}

impl LineWrapper {
    pub fn new(line: &str, max_cols: usize) -> Self {
        Self::with_tab(line, max_cols, 4)
    }

    pub fn with_tab(line: &str, max_cols: usize, tab: usize) -> Self {
        let mut wrapper = Self {
            tab: tab.max(1),
            line: line.to_string(),
            max_cols: max_cols.max(1),
            ranges: Vec::new(),
        };
        wrapper.invalidate();
        wrapper
    }

    pub fn set_line(&mut self, line: &str) {
        self.line = line.to_string();
        self.invalidate();
    }

    pub fn set_max_cols(&mut self, max_cols: usize) {
        self.max_cols = max_cols.max(1);
        self.invalidate();
    }

    pub fn invalidate(&mut self) {
        self.ranges.clear();
        if self.line.len().saturating_mul(self.tab) <= self.max_cols {
            self.ranges.push(0..self.line.len());
            return;
        }
        let mut start = 0;
        loop {
            let rest = &self.line[start..];
            let mut width = 0;
            let mut boundary = 0;
            let mut take = rest.len();
            for (i, glyph) in rest.grapheme_indices(true) {
                let next = width + advance(glyph, width, self.tab);
                if next > self.max_cols && i > 0 {
                    take = if boundary == 0 { i } else { boundary };
                    break;
                }
                width = next;
                if glyph.trim().is_empty() && i != 0 { boundary = i + glyph.len(); }
            }
            self.ranges.push(start..start + take);
            start += take;
            if start == self.line.len() { break; }
        }
    }

    pub fn wrap_ranges(&self) -> &[Range<usize>] {
        &self.ranges
    }

    pub fn visual_line_count(&self) -> usize {
        self.ranges.len()
    }

    pub fn max_cols(&self) -> usize {
        self.max_cols
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn visual_position(&self, logical_byte: usize) -> (usize, usize) {
        let byte = floor_char_boundary(&self.line, logical_byte.min(self.line.len()));
        let last = self.ranges.len().saturating_sub(1);
        let v = self.ranges.partition_point(|r| r.end <= byte).min(last);
        let col = display_width(&self.line[self.ranges[v].start..byte], self.tab);
        (v, col)
    }

    pub fn logical_byte(&self, visual_line: usize, visual_col: usize) -> usize {
        let Some(range) = self.ranges.get(visual_line.min(self.ranges.len().saturating_sub(1))) else {
            return 0;
        };
        range.start + byte_at_cell(&self.line[range.clone()], visual_col, self.tab)
    }
}

fn advance(glyph: &str, col: usize, tab: usize) -> usize {
    if glyph == "\t" { tab.max(1) - col % tab.max(1) } else { glyph.width() }
}

pub fn grapheme_cells(text: &str, tab: usize) -> impl Iterator<Item = (usize, &str, Range<usize>)> {
    text.grapheme_indices(true).scan(0, move |col, (byte, glyph)| {
        let start = *col;
        *col += advance(glyph, start, tab);
        Some((byte, glyph, start..*col))
    })
}

pub fn display_width(text: &str, tab: usize) -> usize {
    if text.is_ascii() && !text.contains('\t') { return text.len(); }
    text.graphemes(true).fold(0, |n, g| n + advance(g, n, tab))
}

pub fn byte_at_cell(text: &str, target: usize, tab: usize) -> usize {
    if text.is_ascii() && !text.contains('\t') { return target.min(text.len()); }
    let mut col = 0;
    for (i, g) in text.grapheme_indices(true) {
        let width = advance(g, col, tab);
        if target < col + width.div_ceil(2) { return i; }
        col += width;
    }
    text.len()
}

#[derive(Debug)]
pub struct InlineSpan {
    pub id: usize,
    pub display: Range<usize>,
    source: Range<usize>,
    // Only replacement text needs interior caret positions. Insertions have one source anchor.
    boundaries: Vec<(usize, usize)>,
}

#[derive(Debug)]
pub struct ProjectedLine {
    pub text: String,
    pub spans: Vec<InlineSpan>,
}

impl ProjectedLine {
    pub fn new(source: &str, mut edits: Vec<(Range<usize>, &str, usize)>) -> Self {
        edits.sort_by_key(|(range, _, _)| (range.start, range.end));
        let mut text = String::with_capacity(source.len());
        let mut spans = Vec::with_capacity(edits.len());
        let mut cursor = 0;
        for (range, label, id) in edits {
            let Some(original) = source.get(range.clone()) else { continue };
            if range.start < cursor || label.is_empty() { continue; }
            text.push_str(&source[cursor..range.start]);
            let start = text.len();
            text.push_str(label);
            let mut boundaries = Vec::new();
            if !original.is_empty() {
                let glyphs: Vec<_> = label.grapheme_indices(true).map(|(i, _)| i).collect();
                let count = original.graphemes(true).count();
                for (i, (byte, _)) in original.grapheme_indices(true).enumerate() {
                    let col = i * glyphs.len() / count;
                    if boundaries.last().is_none_or(|&(_, x)| x != start + glyphs[col]) {
                        boundaries.push((range.start + byte, start + glyphs[col]));
                    }
                }
                boundaries.push((range.end, text.len()));
            }
            cursor = range.end;
            spans.push(InlineSpan { id, display: start..text.len(), source: range, boundaries });
        }
        text.push_str(&source[cursor..]);
        Self { text, spans }
    }

    pub fn display_byte(&self, byte: usize) -> usize {
        let count = self.spans.partition_point(|s| s.source.end < byte || (s.source.end == byte && !s.source.is_empty()));
        if let Some(span) = self.spans.get(count).filter(|s| s.source.contains(&byte)) {
            let i = span.boundaries.partition_point(|&(b, _)| b <= byte);
            return span.boundaries[i - 1].1;
        }
        if count == 0 { return byte; }
        let prev = &self.spans[count - 1];
        prev.display.end + (byte - prev.source.end)
    }

    pub fn display_range(&self, range: Range<usize>) -> Range<usize> {
        let mut start = self.display_byte(range.start);
        if !range.is_empty() {
            let end = self.spans.partition_point(|s| s.source.end <= range.start);
            if let Some(span) = self.spans[..end].last().filter(|s| s.source.start == range.start) {
                start = span.display.end;
            }
        }
        start..self.display_byte(range.end)
    }

    pub fn source_byte(&self, byte: usize) -> usize {
        let count = self.spans.partition_point(|s| s.display.end <= byte);
        if let Some(span) = self.spans.get(count).filter(|s| s.display.contains(&byte)) {
            if span.source.is_empty() { return span.source.start; }
            let i = span.boundaries.partition_point(|&(_, x)| x <= byte);
            let (left, x) = span.boundaries[i - 1];
            let (right, y) = span.boundaries[i];
            return if byte - x < y - byte { left } else { right };
        }
        if count == 0 { return byte; }
        let prev = &self.spans[count - 1];
        prev.source.end + (byte - prev.display.end)
    }
}

#[derive(Clone, Default)]
pub struct Layout {
    projections: Arc<std::collections::BTreeMap<usize, ProjectedLine>>,
    pub projected_width: usize,
    starts: Arc<[usize]>,
    pub total: usize,
    pub cols: usize,
    pub tab: usize,
}

impl Layout {
    pub fn new(buffer: &TextBuffer, cols: usize, tab: usize) -> Self {
        if cols == 0 {
            return Self { total: buffer.len_lines(), cols, tab, ..Self::default() };
        }
        let mut starts = Vec::with_capacity(buffer.len_lines()+1);
        let mut total = 0;
        for line in buffer.rope.lines() {
            starts.push(total);
            total += if line.len_bytes().saturating_mul(tab.max(1)) <= cols {
                1
            } else {
                let owned;
                let text = match line.as_str() {
                    Some(s) => s,
                    None => { owned = line.to_string(); &owned }
                };
                let text = text.trim_end_matches('\n');
                if text.len() <= cols && !text.contains('\t') { 1 }
                else { LineWrapper::with_tab(text,cols,tab).visual_line_count() }
            };
        }
        starts.push(total);
        Self { starts: starts.into(), total, cols, tab, ..Self::default() }
    }

    pub fn project(&mut self, lines: std::collections::BTreeMap<usize, ProjectedLine>, buffer: &TextBuffer) {
        if lines.is_empty() { return; }
        self.projected_width = lines.values().map(|line| display_width(&line.text, self.tab)).max().unwrap_or(0);
        if self.cols != 0 {
            let starts = Arc::make_mut(&mut self.starts);
            let mut cursor = 0;
            let mut delta = 0isize;
            for (&row, line) in lines.range(..buffer.len_lines()) {
                let count = LineWrapper::with_tab(&line.text, self.cols, self.tab).visual_line_count();
                let previous = starts[row + 1] - starts[row];
                for start in &mut starts[cursor..=row] { *start = start.saturating_add_signed(delta); }
                cursor = row + 1;
                delta += count as isize - previous as isize;
            }
            for start in &mut starts[cursor..] { *start = start.saturating_add_signed(delta); }
            self.total = self.total.saturating_add_signed(delta);
        }
        self.projections = Arc::new(lines);
    }

    pub fn projection(&self, row: usize) -> Option<&ProjectedLine> {
        self.projections.get(&row)
    }

    pub fn top(&self, row: usize) -> usize {
        self.starts.get(row).copied().unwrap_or(row.min(self.total))
    }

    pub fn source_row(&self, visual: usize) -> usize {
        let visual = visual.min(self.total.saturating_sub(1));
        if self.cols == 0 { return visual; }
        self.starts.partition_point(|&n| n <= visual).saturating_sub(1)
    }

    pub fn segments(&self, text: &str) -> LineWrapper {
        LineWrapper::with_tab(text, if self.cols == 0 { usize::MAX } else { self.cols },self.tab)
    }

    pub fn position(&self, buffer: &TextBuffer, pt: editor_core::Point) -> (usize, usize) {
        let (local, col) = if let Some(line) = self.projection(pt.row) {
            self.segments(&line.text).visual_position(line.display_byte(pt.column))
        } else {
            self.segments(&buffer.line_text(pt.row)).visual_position(pt.column)
        };
        (self.top(pt.row) + local, col)
    }

    pub fn hit(&self, buffer: &TextBuffer, visual: usize, col: usize) -> editor_core::Point {
        let row = self.source_row(visual);
        let projected = self.projection(row);
        let line = match projected {
            Some(line) => self.segments(&line.text),
            None => self.segments(&buffer.line_text(row)),
        };
        let part = visual.saturating_sub(self.top(row)).min(line.visual_line_count()-1);
        let mut column = line.logical_byte(part, col);
        if part+1 < line.visual_line_count() && column == line.ranges[part].end {
            column = line.line[..column].grapheme_indices(true).next_back().map_or(0, |(i,_)| i);
        }
        editor_core::Point { row, column: projected.map_or(column, |p| p.source_byte(column)) }
    }

    pub fn reveal(&self, viewport: &mut super::ViewportMetrics, (row,col): (usize,usize), visible: usize,
                  width: f32, advance: f32, beyond: bool) {
        let h = viewport.line_height_px;
        let first = (viewport.scroll_offset_y / h).floor() as usize;
        let max_y = super::ViewportMetrics::last_top_row(self.total, visible, beyond) as f32 * h;
        if row < first { viewport.scroll_offset_y = row as f32 * h; }
        else if row >= first + visible { viewport.scroll_offset_y = row.saturating_sub(visible.saturating_sub(2)) as f32 * h; }
        viewport.scroll_offset_y = viewport.scroll_offset_y.clamp(0.0, max_y);
        let x = col as f32 * advance;
        let margin = (width * 0.25).min(16.0);
        if self.cols != 0 { viewport.scroll_offset_x = 0.0; }
        else if x < viewport.scroll_offset_x { viewport.scroll_offset_x = (x - margin).max(0.0); }
        else if x + advance > viewport.scroll_offset_x + width { viewport.scroll_offset_x = (x + margin.max(advance) - width).max(0.0); }
    }
}

pub fn floor_char_boundary(s: &str, idx: usize) -> usize {
    let mut idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn visual_line_offsets(buffer: &TextBuffer, max_cols: usize) -> Vec<usize> {
    Layout::new(buffer,max_cols.max(1),4).starts.to_vec()
}

pub fn visual_line_of(buffer: &TextBuffer, max_cols: usize, row: usize, byte_col: usize) -> usize {
    let offsets = visual_line_offsets(buffer, max_cols);
    let start = offsets.get(row).copied().unwrap_or(0);
    let text = buffer.line_text(row);
    let wrapper = LineWrapper::new(&text, max_cols);
    start + wrapper.visual_position(byte_col).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::BufferId;

    fn assert_well_formed(line: &str, max_cols: usize) -> LineWrapper {
        let wrapper = LineWrapper::new(line, max_cols);
        let ranges = wrapper.wrap_ranges();
        assert!(!ranges.is_empty());
        assert_eq!(ranges[0].start, 0);
        assert_eq!(ranges[ranges.len() - 1].end, line.len());
        for (i, r) in ranges.iter().enumerate() {
            assert!(r.start <= r.end);
            assert!(line.is_char_boundary(r.start) && line.is_char_boundary(r.end));
            assert!(line[r.clone()].chars().count() <= max_cols);
            if i > 0 {
                assert_eq!(ranges[i - 1].end, r.start);
            }
        }
        let joined: String = ranges.iter().map(|r| &line[r.clone()]).collect();
        assert_eq!(joined, line);
        wrapper
    }

    fn sample_files() -> &'static [(&'static str, &'static str)] {
        &[
            ("style.css", ".panel { background: linear-gradient(135deg, rgba(16, 18, 27, 0.95), rgba(42, 12, 24, 0.9)); border: 1px solid #7f1d3a; }"),
            ("app.js", "export const renderEditorViewport = (state, theme, palette, options) => { return state.selections.map((sel, idx) => highlightLine(state.buffer.lineText(sel.start), theme, palette)); };"),
            ("main.rs", "pub fn ensure_editor_cursor_visible(&mut self) { let viewport = self.open_tabs.get_mut(idx).map(|tab| &mut tab.viewport); if let Some(v) = viewport { v.scroll_offset_x = caret_x; } }"),
            ("script.py", "def build_wrapped_segments(line: str, max_cols: int, preserve_indent: bool = True) -> list[str]:\n    return [part for part in split_inclusive(line, ' ') if part]"),
        ]
    }

    #[test]
    fn inline_replacements_wrap_and_map_clicks_to_original_graphemes() {
        let source = "😀abc\t界";
        let buffer = TextBuffer::from_str(BufferId(4), &format!("{source}\nnext"));
        for cols in [0, 6, 12] {
            let projection = ProjectedLine::new(source, vec![(4..7, "long e\u{301} translation", 0), (7..7, "!", 1)]);
            assert_eq!(projection.text, "😀long e\u{301} translation!\t界");
            assert_eq!(&projection.text[projection.display_range(4..7)], "long e\u{301} translation");
            assert_eq!(&projection.text[projection.display_range(7..8)], "\t");
            assert_eq!(projection.display_byte(7), "😀long e\u{301} translation".len());
            let mut layout = Layout::new(&buffer, cols, 4);
            layout.project([(0, projection)].into(), &buffer);
            let visible = &layout.projection(0).unwrap().text;
            assert_eq!(layout.top(1), layout.segments(visible).visual_line_count());
            assert_eq!(layout.total, layout.top(1) + 1);
            assert_eq!(layout.source_row(layout.top(1)), 1);
            for column in [0, 4, 5, 6, 7, 8, source.len()] {
                let point = editor_core::Point { row: 0, column };
                let (row, col) = layout.position(&buffer, point);
                assert_eq!(layout.hit(&buffer, row, col), point);
            }
            assert_eq!(layout.projected_width, display_width(visible, 4));
            assert_eq!(buffer.line_text(0), source);
        }
    }

    #[test]
    fn blank_and_trailing_lines_have_a_caret_position() {
        let empty = assert_well_formed("", 24);
        assert_eq!(empty.visual_position(0), (0, 0));
        let buffer = TextBuffer::from_str(BufferId(2), "abcdefgh\n\n");
        assert_eq!(visual_line_offsets(&buffer, 4), [0, 2, 3, 4]);
    }

    #[test]
    fn wrap_uses_display_cells_for_tabs_wide_and_combining_text() {
        let sample = "\t\u{754c}e\u{301}x";
        let line = LineWrapper::new(sample, 7);
        assert_eq!(line.visual_position(1), (0,4));
        assert_eq!(line.visual_position(4), (0,6));
        assert_eq!(line.logical_byte(0,6), 4);
        assert_eq!(line.visual_position(sample.len()), (1,1));
    }

    #[test]
    fn wrap_ranges_cover_every_language_sample() {
        for (name, content) in sample_files() {
            for line in content.lines() {
                for cols in [12, 20, 40, 80] {
                    let wrapper = assert_well_formed(line, cols);
                    assert!(wrapper.visual_line_count() >= 1, "{name}");
                }
            }
        }
    }

    #[test]
    fn long_unbroken_token_and_unicode_wrap_by_chars() {
        let line = "const url = \"https://example.com/αβγδ/😀😀😀/very-long-unbroken-token-segment-0123456789\";";
        let wrapper = assert_well_formed(line, 16);
        assert!(wrapper.visual_line_count() > 4);
        for (byte, ch) in line.char_indices() {
            let (v, col) = wrapper.visual_position(byte);
            assert_eq!(wrapper.logical_byte(v, col), byte, "byte {byte} char {ch}");
        }
        assert_eq!(wrapper.visual_position(line.len()), (wrapper.visual_line_count() - 1, display_width(&line[wrapper.wrap_ranges().last().unwrap().clone()],4)));
    }

    #[test]
    fn caret_maps_to_visual_line_and_roundtrips() {
        for (_, content) in sample_files() {
            for line in content.lines() {
                let wrapper = assert_well_formed(line, 18);
                for (byte, _) in line.char_indices() {
                    let (v, col) = wrapper.visual_position(byte);
                    assert_eq!(wrapper.logical_byte(v, col), byte);
                    assert!(col <= 18);
                }
            }
        }
    }

    #[test]
    fn set_max_cols_and_invalidate_refresh_ranges() {
        let mut wrapper = LineWrapper::new("alpha beta gamma delta epsilon", 100);
        assert_eq!(wrapper.visual_line_count(), 1);
        wrapper.set_max_cols(10);
        assert!(wrapper.visual_line_count() > 1);
        wrapper.set_line("short");
        assert_eq!(wrapper.visual_line_count(), 1);
        assert_eq!(wrapper.logical_byte(0, 5), 5);
    }

    #[test]
    fn viewport_keeps_middle_of_long_lines_visible_and_maps_clicks() {
        for (name,sample) in sample_files() {
            let line = sample.lines().next().unwrap().repeat(15);
            let buffer = TextBuffer::from_str(BufferId(9), &format!("\n{line}\nlast\n"));
            let mut viewport = crate::ViewportMetrics {line_height_px: 20., ..Default::default()};
            for cols in [0, 24, 40, 12, 0] {
                let layout = Layout::new(&buffer, cols, 4);
                let caret = editor_core::Point {row:1,column:line.len()};
                let at = layout.position(&buffer, caret);
                layout.reveal(&mut viewport, at, 6, 200., 8., false);
                let top = (viewport.scroll_offset_y / 20.) as usize;
                assert!((top..top+6).contains(&at.0), "{name}");
                if cols > 0 {
                    assert_eq!(viewport.scroll_offset_x, 0.);
                    assert_eq!(layout.source_row(top),1);
                    assert_eq!(layout.position(&buffer,layout.hit(&buffer,top,0)), (top,0));
                } else {
                    assert!(viewport.scroll_offset_x > 0.);
                    assert!(at.1 as f32*8. - viewport.scroll_offset_x < 200.);
                }
                assert_eq!(layout.hit(&buffer,at.0,at.1),caret);
                assert_eq!(layout.source_row(layout.total-1),3);
            }
        }
    }

    #[test]
    fn typing_reflows_cached_layout_and_keeps_caret_clickable() {
        use editor_core::{Selection, TextEdit};
        for (name, sample) in sample_files() {
            let mut ed = crate::EditorViewState::from_text(3, "\n\n");
            ed.selections = vec![Selection::caret(1)];
            let input = format!("\t{sample}\u{754c}{}", "a".repeat(80));
            for ch in input.chars() {
                let head = ed.selections[0].head;
                let after = vec![Selection::caret(head + ch.len_utf8())];
                let edit = TextEdit { range: head..head, new_text: ch.to_string() };
                assert!(ed.buffer.apply_edits(vec![edit], ed.selections.clone(), after.clone(), true));
                ed.selections = after;
                let layout = ed.layout_for(15, 4);
                let point = ed.active_point();
                let at = layout.position(&ed.buffer, point);
                layout.reveal(&mut ed.viewport, at, 3, 120., 8., false);
                let top = (ed.viewport.scroll_offset_y / ed.viewport.line_height_px) as usize;
                assert!((top..top + 3).contains(&at.0), "{name} at {head}");
                assert_eq!(layout.hit(&ed.buffer, at.0, at.1), point, "{name} at {head}");
                assert_eq!(layout.source_row(layout.total - 1), ed.buffer.len_lines() - 1);
            }
        }
    }

    #[test]
    fn buffer_visual_offsets_track_multiple_rows() {
        let buffer = TextBuffer::from_str(
            BufferId(1),
            "a very long css selector rule .foo .bar .baz .qux { color: red; }\nshort\n😀😀😀😀😀😀😀😀😀😀😀😀",
        );
        let offsets = visual_line_offsets(&buffer, 12);
        assert_eq!(offsets[0], 0);
        assert_eq!(offsets[3], offsets[2] + LineWrapper::new(&buffer.line_text(2), 12).visual_line_count());
        assert!(offsets[1] > 1);
        let wraps2 = LineWrapper::new(&buffer.line_text(2), 12).visual_line_count();
        assert_eq!(offsets.last().copied(), Some(offsets[2] + wraps2));
    }
}
