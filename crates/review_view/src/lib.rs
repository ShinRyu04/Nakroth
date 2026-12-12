use git_ui::{compute_diff_hunks, DiffHunk, DiffLine};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HunkDecision {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewHunk {
    pub id: usize,
    pub hunk: DiffHunk,
    pub decision: HunkDecision,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileReviewSession {
    pub path: PathBuf,
    pub original_text: String,
    pub proposed_text: String,
    pub hunks: Vec<ReviewHunk>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub diff_staged: bool,
}

impl FileReviewSession {
    pub fn from_texts(path: PathBuf, original: String, proposed: String) -> Self {
        let hunks = compute_diff_hunks(&original, &proposed)
            .into_iter()
            .enumerate()
            .map(|(id, hunk)| ReviewHunk {
                id,
                hunk,
                decision: HunkDecision::Pending,
            })
            .collect();
        Self {
            path,
            original_text: original,
            proposed_text: proposed,
            hunks,
            read_only: false,
            diff_staged: false,
        }
    }

    pub fn decide_hunk(&mut self, hunk_id: usize, decision: HunkDecision) -> bool {
        if self.read_only { return false; }
        if let Some(h) = self.hunks.iter_mut().find(|h| h.id == hunk_id) {
            h.decision = decision;
            true
        } else {
            false
        }
    }

    pub fn accept_all(&mut self) {
        if self.read_only { return; }
        for h in &mut self.hunks {
            h.decision = HunkDecision::Accepted;
        }
    }

    pub fn reject_all(&mut self) {
        if self.read_only { return; }
        for h in &mut self.hunks {
            h.decision = HunkDecision::Rejected;
        }
    }

    /// Reconstructs the resulting file text by applying Accepted (and Pending) hunks
    /// while reverting any Rejected hunks back to original lines!
    pub fn materialize_result(&self) -> String {
        let orig_lines: Vec<&str> = self.original_text.lines().collect();
        let mut out: Vec<String> = Vec::new();
        let mut cursor = 0usize; // 0-based index into orig_lines

        for rh in &self.hunks {
            let start0 = rh.hunk.old_start.saturating_sub(1);
            while cursor < start0 && cursor < orig_lines.len() {
                out.push(orig_lines[cursor].to_string());
                cursor += 1;
            }
            match rh.decision {
                HunkDecision::Rejected => {
                    for _ in 0..rh.hunk.old_count {
                        if cursor < orig_lines.len() {
                            out.push(orig_lines[cursor].to_string());
                            cursor += 1;
                        }
                    }
                }
                HunkDecision::Accepted | HunkDecision::Pending => {
                    cursor = (cursor + rh.hunk.old_count).min(orig_lines.len());
                    for line in &rh.hunk.lines {
                        if let DiffLine::Added(s) | DiffLine::Context(s) = line {
                            out.push(s.clone());
                        }
                    }
                }
            }
        }
        while cursor < orig_lines.len() {
            out.push(orig_lines[cursor].to_string());
            cursor += 1;
        }
        let mut joined = out.join("\n");
        if self.original_text.ends_with('\n') || self.proposed_text.ends_with('\n') {
            joined.push('\n');
        }
        joined
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewAnnotationNote {
    pub id: String,
    pub file: PathBuf,
    pub start_line: usize,
    pub end_line: usize,
    pub code_excerpt: String,
    pub comment: String,
    pub resolved: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ReviewNoteStore {
    pub notes: Vec<ReviewAnnotationNote>,
}

impl ReviewNoteStore {
    pub fn add_note(
        &mut self,
        file: PathBuf,
        start_line: usize,
        end_line: usize,
        code_excerpt: String,
        comment: String,
    ) -> String {
        let id = format!("note-{}", self.notes.len() + 1);
        self.notes.push(ReviewAnnotationNote {
            id: id.clone(),
            file,
            start_line,
            end_line,
            code_excerpt,
            comment,
            resolved: false,
        });
        id
    }

    pub fn pending_count(&self) -> usize {
        self.notes.iter().filter(|n| !n.resolved).count()
    }

    /// Formats all unresolved notes into a structured batch prompt for `[ ✳ Send N Review Notes to Agent ]`.
    pub fn format_batch_prompt(&self) -> String {
        let pending: Vec<&ReviewAnnotationNote> = self.notes.iter().filter(|n| !n.resolved).collect();
        let mut out = format!("Please address these {} inline review notes:\n", pending.len());
        for (i, n) in pending.iter().enumerate() {
            out.push_str(&format!(
                "\n{}. `{}` (L{}-L{}): {}\n```\n{}\n```\n",
                i + 1,
                n.file.display(),
                n.start_line,
                n.end_line,
                n.comment,
                n.code_excerpt
            ));
        }
        out
    }

    pub fn mark_resolved(&mut self, id: &str) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.resolved = true;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineEditSession {
    pub file: PathBuf,
    pub start_line: usize,
    pub end_line: usize,
    pub prompt: String,
    pub selected_code: String,
    pub streaming_replacement: String,
    pub active: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_hunk_1_and_reject_hunk_2_materializes_exact_partial_diff() {
        let orig = "line1\nline2\nline3\nline4\nline5\n";
        let prop = "line1_accepted\nline2\nline3\nline4\nline5_rejected\n";
        let mut session = FileReviewSession::from_texts("src/lib.rs".into(), orig.into(), prop.into());
        assert_eq!(session.hunks.len(), 2);
        session.decide_hunk(0, HunkDecision::Accepted);
        session.decide_hunk(1, HunkDecision::Rejected);
        let result = session.materialize_result();
        assert_eq!(result, "line1_accepted\nline2\nline3\nline4\nline5\n");
    }

    #[test]
    fn review_notes_batch_submit_and_resolve() {
        let mut store = ReviewNoteStore::default();
        let id1 = store.add_note(
            "auth.rs".into(),
            42,
            44,
            "let x = val.unwrap();".into(),
            "Jangan pakai unwrap di sini, return Result".into(),
        );
        store.add_note(
            "ui.rs".into(),
            108,
            108,
            "border_color(red)".into(),
            "Ganti warna border ini ke border_hairline".into(),
        );
        assert_eq!(store.pending_count(), 2);
        let prompt = store.format_batch_prompt();
        assert!(prompt.contains("auth.rs") && prompt.contains("ui.rs"));
        store.mark_resolved(&id1);
        assert_eq!(store.pending_count(), 1);
    }
}
