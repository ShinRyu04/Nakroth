use editor_core::{Selection, TextBuffer, TextEdit};
use std::ops::Range;

/// Tracks active IME composition (Japanese/CJK/Indonesian/Windows Win+. Emoji)
/// so UTF-8 byte offsets are never split mid-codepoint.
#[derive(Debug, Clone, Default)]
pub struct ImeCompositionState {
    pub marked_range: Option<Range<usize>>,
    pub selected_range: Range<usize>,
}

impl ImeCompositionState {
    pub fn replace_and_mark(
        &mut self,
        buf: &mut TextBuffer,
        range: Option<Range<usize>>,
        new_text: &str,
    ) -> Range<usize> {
        let target = range
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = buf.clamp_char_boundary(target.start);
        let end = buf.clamp_char_boundary(target.end.max(start));
        buf.apply_edits(
            vec![TextEdit {
                range: start..end,
                new_text: new_text.to_string(),
            }],
            vec![Selection::caret(start)],
            vec![Selection::caret(start + new_text.len())],
            false,
        );
        let new_range = start..(start + new_text.len());
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(new_range.clone())
        };
        self.selected_range = (start + new_text.len())..(start + new_text.len());
        new_range
    }

    pub fn commit_text(&mut self, buf: &mut TextBuffer, text: &str) -> usize {
        let range = self.replace_and_mark(buf, None, text);
        self.marked_range = None;
        range.end
    }
}
