pub mod brackets;
pub mod editor_cmds;
pub mod encoding;
pub mod hot_exit;
pub mod multicursor;
pub mod snippets;

use anyhow::Result;
use encoding::{decode_bytes, encode_bytes, FileEncoding, LineEnding};
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub use brackets::{find_matching_bracket, insert_auto_pair, rainbow_bracket_levels, RAINBOW_BRACKET_HEX};
pub use editor_cmds::{delete_line, duplicate_line_down, line_comment_prefix, move_line_up, toggle_line_comment};
pub use encoding::DecodedText;
pub use hot_exit::{
    hot_exit_file_path, load_workspace_hot_exit, remove_hot_exit_snapshot, save_hot_exit_snapshot,
    AutoSaveMode, HotExitSnapshot,
};
pub use multicursor::SelectionSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BufferId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Point {
    pub row: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
    pub goal_column: Option<u32>,
}

impl Selection {
    pub fn caret(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
            goal_column: None,
        }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub new_text: String,
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub id: u64,
    pub timestamp: Instant,
    pub edits: Vec<TextEdit>,
    pub inverse_edits: Vec<TextEdit>,
    pub cursors_before: Vec<Selection>,
    pub cursors_after: Vec<Selection>,
}

#[derive(Debug, Default)]
pub struct TransactionHistory {
    undo_stack: Vec<Transaction>,
    redo_stack: Vec<Transaction>,
    next_id: u64,
}

impl TransactionHistory {
    pub fn push(&mut self, tx: Transaction, allow_merge: bool) {
        self.redo_stack.clear();
        if allow_merge {
            if let Some(last) = self.undo_stack.last_mut() {
                if last.edits.len() == 1
                    && tx.edits.len() == 1
                    && tx.timestamp.duration_since(last.timestamp) < Duration::from_millis(350)
                {
                    let prev_e = &last.edits[0];
                    let curr_e = &tx.edits[0];
                    let prev_end = prev_e.range.start + prev_e.new_text.len();
                    // Merge contiguous single-char typing without whitespace boundary
                    if curr_e.range.start == prev_end
                        && curr_e.range.is_empty()
                        && !curr_e.new_text.contains('\n')
                        && !curr_e.new_text.contains(' ')
                    {
                        last.edits[0].new_text.push_str(&curr_e.new_text);
                        last.inverse_edits[0].range.end += curr_e.new_text.len();
                        last.cursors_after = tx.cursors_after;
                        last.timestamp = tx.timestamp;
                        return;
                    }
                }
            }
        }
        self.undo_stack.push(tx);
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}

pub fn disk_fingerprint(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

pub struct TextBuffer {
    pub id: BufferId,
    pub file_path: Option<PathBuf>,
    pub rope: Rope,
    pub encoding: FileEncoding,
    pub has_bom: bool,
    pub line_ending: LineEnding,
    pub version: u64,
    pub saved_version: u64,
    pub disk_mtime: Option<SystemTime>,
    pub disk_fingerprint: Option<[u8; 32]>,
    pub history: TransactionHistory,
    pub read_only: bool,
}

impl TextBuffer {
    pub fn from_str(id: BufferId, text: &str) -> Self {
        let normalized = text.replace("\r\n", "\n");
        Self {
            id,
            file_path: None,
            rope: Rope::from_str(&normalized),
            encoding: FileEncoding::Utf8,
            has_bom: false,
            line_ending: LineEnding::Lf,
            version: 0,
            saved_version: 0,
            disk_mtime: None,
            disk_fingerprint: None,
            history: TransactionHistory::default(),
            read_only: false,
        }
    }

    pub fn open_file(id: BufferId, path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        Ok(Self::from_file_bytes(id, path, &bytes))
    }

    pub fn from_file_bytes(id: BufferId, path: &Path, bytes: &[u8]) -> Self {
        let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        let decoded = decode_bytes(bytes);
        Self {
            id,
            file_path: Some(path.to_path_buf()),
            rope: Rope::from_str(&decoded.text),
            encoding: decoded.encoding,
            has_bom: decoded.has_bom,
            line_ending: decoded.line_ending,
            version: 0,
            saved_version: 0,
            disk_mtime: mtime,
            disk_fingerprint: Some(disk_fingerprint(bytes)),
            history: TransactionHistory::default(),
            read_only: false,
        }
    }

    pub fn save_to_path(&mut self, path: &Path) -> Result<()> {
        anyhow::ensure!(!self.read_only, "Buffer is read-only");
        let text = self.rope.to_string();
        let raw = encode_bytes(
            &text,
            self.encoding,
            self.has_bom,
            self.line_ending,
        );
        if matches!(self.encoding, FileEncoding::ShiftJis | FileEncoding::Windows1252) {
            let (_, _, lossy) = match self.encoding {
                FileEncoding::ShiftJis => encoding_rs::SHIFT_JIS.encode(&text),
                _ => encoding_rs::WINDOWS_1252.encode(&text),
            };
            anyhow::ensure!(!lossy, "This file contains characters not supported by {}. Choose UTF-8 before saving.", self.encoding.label());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, &raw)?;
        self.disk_fingerprint = Some(disk_fingerprint(&raw));
        self.file_path = Some(path.to_path_buf());
        self.saved_version = self.version;
        self.disk_mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        Ok(())
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line_text(&self, row: usize) -> String {
        if row >= self.rope.len_lines() {
            return String::new();
        }
        let mut line = self.rope.line(row).to_string();
        if line.ends_with('\n') { line.pop(); }
        line
    }

    pub fn slice_bytes(&self, range: Range<usize>) -> String {
        let len = self.rope.len_bytes();
        let s = self.clamp_char_boundary(range.start.min(len));
        let e = self.clamp_char_boundary(range.end.min(len));
        if s >= e {
            return String::new();
        }
        self.rope.byte_slice(s..e).to_string()
    }

    pub fn point_to_byte(&self, point: Point) -> usize {
        let row = point.row.min(self.rope.len_lines().saturating_sub(1));
        let line_start = self.rope.line_to_byte(row);
        let line = self.rope.line(row);
        let has_lf = line.len_bytes() > 0 && line.byte(line.len_bytes() - 1) == b'\n';
        let line_bytes = line.len_bytes() - usize::from(has_lf);
        let clamped_col = point.column.min(line_bytes);
        self.clamp_char_boundary(line_start + clamped_col)
    }

    pub fn byte_to_point(&self, byte_offset: usize) -> Point {
        let clamped = self.clamp_char_boundary(byte_offset.min(self.rope.len_bytes()));
        let row = self.rope.byte_to_line(clamped);
        let line_start = self.rope.line_to_byte(row);
        Point {
            row,
            column: clamped - line_start,
        }
    }

    pub fn byte_to_utf16_col(&self, byte_offset: usize) -> (usize, usize) {
        let pt = self.byte_to_point(byte_offset);
        let line_start = self.rope.line_to_byte(pt.row);
        let slice = self.rope.byte_slice(line_start..(line_start + pt.column));
        let utf16_col: usize = slice.chars().map(char::len_utf16).sum();
        (pt.row, utf16_col)
    }

    pub fn clamp_char_boundary(&self, byte_offset: usize) -> usize {
        let b = byte_offset.min(self.rope.len_bytes());
        if b == self.rope.len_bytes() {
            return b;
        }
        let ch = self.rope.byte_to_char(b);
        self.rope.char_to_byte(ch)
    }

    /// Advances `byte_offset` forward by one full Unicode scalar value (safe for 2–4 byte UTF-8).
    pub fn next_char_boundary(&self, byte_offset: usize) -> usize {
        let len_b = self.rope.len_bytes();
        let b = byte_offset.min(len_b);
        if b >= len_b {
            return len_b;
        }
        let ch = self.rope.byte_to_char(b);
        let next_ch = (ch + 1).min(self.rope.len_chars());
        self.rope.char_to_byte(next_ch)
    }

    /// Applies one or more edits atomically in descending offset order as a single Transaction.
    pub fn apply_edits(
        &mut self,
        mut edits: Vec<TextEdit>,
        cursors_before: Vec<Selection>,
        cursors_after: Vec<Selection>,
        allow_merge: bool,
    ) -> bool {
        if self.read_only || edits.is_empty() {
            return false;
        }
        // Sort descending by start byte so earlier offsets are unaffected
        edits.sort_by(|a, b| b.range.start.cmp(&a.range.start));

        let mut inverse_edits = Vec::with_capacity(edits.len());
        let mut normalized_edits = Vec::with_capacity(edits.len());

        for mut edit in edits {
            if edit.new_text.contains("\r\n") { edit.new_text = edit.new_text.replace("\r\n", "\n"); }
            let start_b = self.clamp_char_boundary(edit.range.start);
            let end_b = self.clamp_char_boundary(edit.range.end.max(start_b));
            let start_c = self.rope.byte_to_char(start_b);
            let end_c = self.rope.byte_to_char(end_b);
            let old_text = self.rope.slice(start_c..end_c).to_string();

            self.rope.remove(start_c..end_c);
            if !edit.new_text.is_empty() {
                self.rope.insert(start_c, &edit.new_text);
            }

            inverse_edits.push(TextEdit {
                range: start_b..(start_b + edit.new_text.len()),
                new_text: old_text,
            });
            normalized_edits.push(TextEdit {
                range: start_b..end_b,
                new_text: edit.new_text,
            });
        }

        // Reverse inverse_edits so applying them in order undoes cleanly
        inverse_edits.reverse();

        let id = self.history.next_id();
        self.history.push(
            Transaction {
                id,
                timestamp: Instant::now(),
                edits: normalized_edits,
                inverse_edits,
                cursors_before,
                cursors_after,
            },
            allow_merge,
        );
        self.version += 1;
        true
    }

    pub fn undo(&mut self) -> Option<Vec<Selection>> {
        let tx = self.history.undo_stack.pop()?;
        for inv in &tx.inverse_edits {
            let start_c = self.rope.byte_to_char(inv.range.start);
            let end_c = self.rope.byte_to_char(inv.range.end);
            self.rope.remove(start_c..end_c);
            if !inv.new_text.is_empty() {
                self.rope.insert(start_c, &inv.new_text);
            }
        }
        let cursors = tx.cursors_before.clone();
        self.history.redo_stack.push(tx);
        self.version += 1;
        Some(cursors)
    }

    pub fn redo(&mut self) -> Option<Vec<Selection>> {
        let tx = self.history.redo_stack.pop()?;
        for edit in &tx.edits {
            let start_c = self.rope.byte_to_char(edit.range.start);
            let end_c = self.rope.byte_to_char(edit.range.end);
            self.rope.remove(start_c..end_c);
            if !edit.new_text.is_empty() {
                self.rope.insert(start_c, &edit.new_text);
            }
        }
        let cursors = tx.cursors_after.clone();
        self.history.undo_stack.push(tx);
        self.version += 1;
        Some(cursors)
    }

    pub fn to_hot_exit_snapshot(&self, title: String, cursors: &[Selection], scroll_row: usize) -> HotExitSnapshot {
        HotExitSnapshot {
            buffer_id: self.id.0,
            file_path: self.file_path.clone(),
            title,
            unsaved_content: self.rope.to_string(),
            encoding: self.encoding,
            has_bom: self.has_bom,
            line_ending: self.line_ending,
            cursor_offsets: cursors.iter().map(|s| (s.anchor, s.head)).collect(),
            scroll_row,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn vertical_movement_stops_before_line_break() {
        let buf = TextBuffer::from_str(BufferId(1), "long\nx\n\nend");
        assert_eq!(buf.point_to_byte(Point { row: 1, column: 4 }), 6);
        assert_eq!(buf.point_to_byte(Point { row: 2, column: 4 }), 7);
    }

    #[test]
    fn paste_keeps_internal_line_breaks_normalized() {
        let mut buf = TextBuffer::from_str(BufferId(11), "");
        assert!(buf.apply_edits(vec![TextEdit {range:0..0, new_text:"a\r\nb".into()}], vec![Selection::caret(0)], vec![Selection::caret(3)], false));
        assert_eq!(buf.rope.to_string(), "a\nb");
        buf.undo();
        assert_eq!(buf.len_bytes(), 0);
    }

    #[test]
    fn nk06_disk_fingerprint_tracks_raw_bytes_not_edited_text() {
        let raw = b"\xef\xbb\xbfline\r\n";
        let mut buf = TextBuffer::from_file_bytes(BufferId(1), Path::new("fixture.txt"), raw);
        buf.rope.insert(0, "local");
        assert_eq!(buf.disk_fingerprint, Some(disk_fingerprint(raw)));
        assert_ne!(buf.disk_fingerprint, Some(disk_fingerprint(b"line\n")));
        assert_eq!(TextBuffer::from_str(BufferId(2), "new").disk_fingerprint, None);
    }

    #[test]
    fn preserves_utf8_bom_and_crlf_on_roundtrip() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let file = std::env::temp_dir().join(format!("nakroth-bom-{nanos}.txt"));
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice(b"line1\r\nline2\r\n");
        fs::write(&file, &raw).unwrap();

        let mut buf = TextBuffer::open_file(BufferId(1), &file).unwrap();
        assert_eq!(buf.encoding, FileEncoding::Utf8);
        assert!(buf.has_bom);
        assert_eq!(buf.line_ending, LineEnding::CrLf);

        buf.apply_edits(
            vec![TextEdit {
                range: 5..5,
                new_text: "!".to_string(),
            }],
            vec![Selection::caret(5)],
            vec![Selection::caret(6)],
            false,
        );
        buf.save_to_path(&file).unwrap();
        let saved = fs::read(&file).unwrap();
        assert!(saved.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(saved.windows(2).any(|w| w == b"\r\n"));
        let _ = fs::remove_file(&file);
    }

    #[test]
    fn hot_exit_roundtrips_dirty_buffer() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-hot-{nanos}"));
        let buf = TextBuffer::from_str(BufferId(7), "unsaved crimson blade");
        let snap = buf.to_hot_exit_snapshot("main.rs".to_string(), &[Selection::caret(7)], 3);
        save_hot_exit_snapshot(&dir, r"D:\Nakroth\App", &snap).unwrap();
        let loaded = load_workspace_hot_exit(&dir, r"D:\Nakroth\App").unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].unsaved_content, "unsaved crimson blade");
        remove_hot_exit_snapshot(&dir, r"D:\Nakroth\App", 7).unwrap();
        assert!(load_workspace_hot_exit(&dir, r"D:\Nakroth\App").unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multicursor_ctrl_d_five_cursors_atomic_edit_and_single_undo() {
        let src = "let x = foo + foo + foo + foo + foo;";
        let mut buf = TextBuffer::from_str(BufferId(2), src);
        let mut sels = SelectionSet::single(Selection::caret(9)); // inside first "foo"
        assert!(sels.select_next_occurrence(&buf)); // selects first foo
        for _ in 0..4 {
            assert!(sels.select_next_occurrence(&buf));
        }
        assert_eq!(sels.len(), 5);
        assert!(sels.insert_text_all(&mut buf, "bar"));
        assert_eq!(buf.rope.to_string(), "let x = bar + bar + bar + bar + bar;");
        assert!(buf.undo().is_some());
        assert_eq!(buf.rope.to_string(), src);
    }

    #[test]
    fn auto_pair_surrounds_selection_and_toggle_comment_works() {
        let mut buf = TextBuffer::from_str(BufferId(3), "kata\nline2");
        let mut sels = SelectionSet::single(Selection {
            anchor: 0,
            head: 4,
            goal_column: None,
        });
        assert!(insert_auto_pair(&mut buf, &mut sels, '"'));
        assert_eq!(buf.line_text(0), "\"kata\"");
        assert!(toggle_line_comment(&mut buf, 1, "rs"));
        assert_eq!(buf.line_text(1), "// line2");
        assert!(toggle_line_comment(&mut buf, 1, "rs"));
        assert_eq!(buf.line_text(1), "line2");
    }

    #[test]
    fn snippet_engine_expands_tab_stops_mirrored_stops_and_vars() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("TM_FILENAME", "nakroth.rs".to_string());
        let mut exp = snippets::expand_snippet(
            "// File: $TM_FILENAME\nfn ${1:strike}(${2:target}: &str) {\n    println!(\"$1\");\n    $0\n}",
            &vars,
        );
        assert!(exp.text.contains("// File: nakroth.rs"));
        assert!(exp.text.contains("fn strike(target: &str)"));
        assert_eq!(exp.tab_stops.len(), 3); // $1, $2, $0
        assert_eq!(exp.tab_stops[0].index, 1);
        assert_eq!(exp.tab_stops[0].ranges.len(), 2); // mirrored $1
        assert_eq!(exp.next_stop().unwrap().index, 2);
        assert_eq!(exp.next_stop().unwrap().index, 0);
    }
}
