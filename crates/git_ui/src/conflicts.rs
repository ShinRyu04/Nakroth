use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictBlock {
    pub byte_range: Range<usize>,
    pub ours_label: String,
    pub ours_text: String,
    pub theirs_label: String,
    pub theirs_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    AcceptCurrent,
    AcceptIncoming,
    AcceptBoth,
}

/// Detects all Git 3-way conflict blocks (`<<<<<<< ... ======= ... >>>>>>>`) in `source`.
pub fn parse_conflict_blocks(source: &str) -> Vec<ConflictBlock> {
    let mut blocks = Vec::new();
    let mut offset = 0usize;
    while let Some(rel_start) = source[offset..].find("<<<<<<<") {
        let start = offset + rel_start;
        let Some(nl1) = source[start..].find('\n') else { break };
        let ours_label = source[start + 7..start + nl1].trim().to_string();
        let ours_start = start + nl1 + 1;

        let Some(rel_mid) = source[ours_start..].find("=======") else { break };
        let mid = ours_start + rel_mid;
        let ours_text = source[ours_start..mid].to_string();
        let Some(nl2) = source[mid..].find('\n') else { break };
        let theirs_start = mid + nl2 + 1;

        let Some(rel_end) = source[theirs_start..].find(">>>>>>>") else { break };
        let end_marker = theirs_start + rel_end;
        let theirs_text = source[theirs_start..end_marker].to_string();
        let end_nl = source[end_marker..]
            .find('\n')
            .map(|n| end_marker + n + 1)
            .unwrap_or(source.len());
        let theirs_label = source[end_marker + 7..end_nl].trim().to_string();

        blocks.push(ConflictBlock {
            byte_range: start..end_nl,
            ours_label,
            ours_text,
            theirs_label,
            theirs_text,
        });
        offset = end_nl;
    }
    blocks
}

pub fn resolve_conflict(source: &str, block: &ConflictBlock, choice: ConflictResolution) -> String {
    let replacement = match choice {
        ConflictResolution::AcceptCurrent => block.ours_text.clone(),
        ConflictResolution::AcceptIncoming => block.theirs_text.clone(),
        ConflictResolution::AcceptBoth => format!("{}{}", block.ours_text, block.theirs_text),
    };
    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..block.byte_range.start]);
    out.push_str(&replacement);
    out.push_str(&source[block.byte_range.end..]);
    out
}

pub fn format_conflict_for_ai(block: &ConflictBlock) -> String {
    format!(
        "Resolve this Git merge conflict intelligently.\n\n### Current ({})\n```\n{}```\n\n### Incoming ({})\n```\n{}```",
        block.ours_label, block.ours_text, block.theirs_label, block.theirs_text
    )
}
