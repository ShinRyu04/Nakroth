use crate::{Point, Selection, TextBuffer, TextEdit};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSet {
    items: Vec<Selection>,
}

impl Default for SelectionSet {
    fn default() -> Self {
        Self {
            items: vec![Selection::caret(0)],
        }
    }
}

impl SelectionSet {
    pub fn single(sel: Selection) -> Self {
        Self { items: vec![sel] }
    }

    pub fn from_vec(items: Vec<Selection>) -> Self {
        let mut s = Self {
            items: if items.is_empty() {
                vec![Selection::caret(0)]
            } else {
                items
            },
        };
        s.normalize();
        s
    }

    pub fn as_slice(&self) -> &[Selection] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn primary(&self) -> Selection {
        self.items[0]
    }

    pub fn normalize(&mut self) {
        self.items.sort_by_key(|s| (s.range().start, s.range().end));
        let mut merged: Vec<Selection> = Vec::with_capacity(self.items.len());
        for sel in self.items.drain(..) {
            if let Some(last) = merged.last_mut() {
                let r1 = last.range();
                let r2 = sel.range();
                if r2.start <= r1.end && !(r1.is_empty() && r2.is_empty() && r1.start != r2.start) {
                    let start = r1.start.min(r2.start);
                    let end = r1.end.max(r2.end);
                    last.anchor = start;
                    last.head = end;
                    continue;
                }
            }
            merged.push(sel);
        }
        self.items = merged;
    }

    pub fn add_or_toggle_caret(&mut self, offset: usize) {
        if self.items.len() > 1 {
            if let Some(pos) = self.items.iter().position(|s| s.head == offset && s.is_empty()) {
                self.items.remove(pos);
                return;
            }
        }
        self.items.push(Selection::caret(offset));
        self.normalize();
    }

    /// Ctrl+D: select word under primary caret, or add next occurrence of selected text.
    pub fn select_next_occurrence(&mut self, buf: &TextBuffer) -> bool {
        let text = buf.rope.to_string();
        let last = *self.items.last().unwrap();
        if last.is_empty() {
            if let Some((ws, we)) = word_bounds_at(&text, last.head) {
                self.items.last_mut().unwrap().anchor = ws;
                self.items.last_mut().unwrap().head = we;
                self.normalize();
                return true;
            }
            return false;
        }
        let needle = &text[last.range()];
        if needle.is_empty() {
            return false;
        }
        let search_from = last.range().end;
        let found = text[search_from..]
            .find(needle)
            .map(|rel| search_from + rel)
            .or_else(|| text[..search_from].find(needle));
        if let Some(pos) = found {
            let new_sel = Selection {
                anchor: pos,
                head: pos + needle.len(),
                goal_column: None,
            };
            if !self.items.iter().any(|s| s.range() == new_sel.range()) {
                self.items.push(new_sel);
                self.normalize();
                return true;
            }
        }
        false
    }

    /// Ctrl+Shift+L: select all occurrences of current selection (or word under caret).
    pub fn select_all_occurrences(&mut self, buf: &TextBuffer) -> usize {
        if self.primary().is_empty() {
            self.select_next_occurrence(buf);
        }
        let text = buf.rope.to_string();
        let needle = text[self.primary().range()].to_string();
        if needle.is_empty() {
            return self.items.len();
        }
        let mut found = Vec::new();
        let mut idx = 0;
        while let Some(rel) = text[idx..].find(&needle) {
            let start = idx + rel;
            let end = start + needle.len();
            found.push(Selection {
                anchor: start,
                head: end,
                goal_column: None,
            });
            idx = end;
        }
        if !found.is_empty() {
            self.items = found;
            self.normalize();
        }
        self.items.len()
    }

    /// Shift+Alt+Drag: rectangular column box selection across rows.
    pub fn rectangular_box(buf: &TextBuffer, start: Point, end: Point) -> Self {
        let r0 = start.row.min(end.row);
        let r1 = start.row.max(end.row).min(buf.len_lines().saturating_sub(1));
        let c0 = start.column.min(end.column);
        let c1 = start.column.max(end.column);
        let mut sels = Vec::new();
        for row in r0..=r1 {
            let a = buf.point_to_byte(Point { row, column: c0 });
            let b = buf.point_to_byte(Point { row, column: c1 });
            sels.push(Selection {
                anchor: a,
                head: b,
                goal_column: Some(c1 as u32),
            });
        }
        Self::from_vec(sels)
    }

    /// Inserts text at all active cursors in ONE atomic transaction (1 Ctrl+Z undoes all).
    pub fn insert_text_all(&mut self, buf: &mut TextBuffer, text: &str) -> bool {
        let before = self.items.clone();
        let edits: Vec<TextEdit> = self
            .items
            .iter()
            .map(|s| TextEdit {
                range: s.range(),
                new_text: text.to_string(),
            })
            .collect();
        let mut delta: isize = 0;
        let mut after = Vec::with_capacity(self.items.len());
        for s in &self.items {
            let r = s.range();
            let new_start = (r.start as isize + delta).max(0) as usize;
            let new_pos = new_start + text.len();
            after.push(Selection::caret(new_pos));
            delta += text.len() as isize - (r.end - r.start) as isize;
        }
        if buf.apply_edits(edits, before, after.clone(), false) {
            self.items = after;
            true
        } else {
            false
        }
    }

    /// Distributes clipboard lines 1:1 when line count equals cursor count.
    pub fn paste_distributed(&mut self, buf: &mut TextBuffer, clipboard: &str) -> bool {
        let lines: Vec<&str> = clipboard.lines().collect();
        if lines.len() == self.items.len() && self.items.len() > 1 {
            let before = self.items.clone();
            let edits: Vec<TextEdit> = self
                .items
                .iter()
                .zip(lines.iter())
                .map(|(s, line)| TextEdit {
                    range: s.range(),
                    new_text: (*line).to_string(),
                })
                .collect();
            let mut delta: isize = 0;
            let mut after = Vec::with_capacity(self.items.len());
            for (s, line) in self.items.iter().zip(lines.iter()) {
                let r = s.range();
                let new_start = (r.start as isize + delta).max(0) as usize;
                after.push(Selection::caret(new_start + line.len()));
                delta += line.len() as isize - (r.end - r.start) as isize;
            }
            if buf.apply_edits(edits, before, after.clone(), false) {
                self.items = after;
                return true;
            }
            return false;
        }
        self.insert_text_all(buf, clipboard)
    }
}

fn word_bounds_at(text: &str, byte_offset: usize) -> Option<(usize, usize)> {
    let clamped = byte_offset.min(text.len());
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = clamped;
    for (idx, ch) in text[..clamped].char_indices().rev() {
        if is_word(ch) {
            start = idx;
        } else {
            break;
        }
    }
    let mut end = clamped;
    for (idx, ch) in text[clamped..].char_indices() {
        if is_word(ch) {
            end = clamped + idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end > start {
        Some((start, end))
    } else {
        None
    }
}
