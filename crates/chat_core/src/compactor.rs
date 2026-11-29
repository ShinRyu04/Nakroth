use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenSaverMode {
    Off,
    Balanced,
    Aggressive,
}

impl Default for TokenSaverMode {
    fn default() -> Self {
        Self::Balanced
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnMessage {
    pub role: String,
    pub content: String,
    pub read_file_path: Option<String>,
    pub is_build_log: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenSaverStats {
    pub saved_tokens_total: u64,
    pub deduplicated_reads: usize,
    pub pruned_logs: usize,
}

pub fn estimate_tokens(text: &str) -> u64 {
    ((text.len() as f64) / 4.0).ceil() as u64
}

/// FluxCode Token Saver Engine (`saver.rs`):
/// 1) Deduplicates stale file reads when the same file is read again later in the thread.
/// 2) Compacts >200-line build/test logs to error/warning/FAILED lines + surrounding context.
pub fn apply_token_saver(
    messages: &mut [TurnMessage],
    mode: TokenSaverMode,
    stats: &mut TokenSaverStats,
) -> u64 {
    if mode == TokenSaverMode::Off {
        return 0;
    }
    let mut saved_now = 0u64;

    // 1. Stale File Read Deduplication
    let mut latest_read_idx: HashMap<String, usize> = HashMap::new();
    for (i, msg) in messages.iter().enumerate() {
        if let Some(p) = &msg.read_file_path {
            latest_read_idx.insert(p.clone(), i);
        }
    }
    for (i, msg) in messages.iter_mut().enumerate() {
        if let Some(p) = &msg.read_file_path {
            if latest_read_idx.get(p).copied() != Some(i) && !msg.content.starts_with("[Superseded") {
                let before = estimate_tokens(&msg.content);
                let replacement = format!(
                    "[Superseded by newer read of {p} at turn #{} — saved {before} tokens]",
                    latest_read_idx[p] + 1
                );
                let after = estimate_tokens(&replacement);
                let diff = before.saturating_sub(after);
                msg.content = replacement;
                saved_now += diff;
                stats.saved_tokens_total += diff;
                stats.deduplicated_reads += 1;
            }
        }
    }

    // 2. Build/Test Log Error Extraction (>200 lines)
    for msg in messages.iter_mut() {
        if msg.is_build_log {
            let lines: Vec<&str> = msg.content.lines().collect();
            if lines.len() > 200 {
                let before = estimate_tokens(&msg.content);
                let mut kept = Vec::new();
                for (idx, line) in lines.iter().enumerate() {
                    if line.contains("error[E")
                        || line.contains("error:")
                        || line.contains("warning:")
                        || line.contains("FAILED")
                        || idx >= lines.len().saturating_sub(20)
                    {
                        kept.push(*line);
                    }
                }
                let pruned = format!(
                    "[Log compacted from {} to {} lines]\n{}",
                    lines.len(),
                    kept.len(),
                    kept.join("\n")
                );
                let after = estimate_tokens(&pruned);
                let diff = before.saturating_sub(after);
                msg.content = pruned;
                saved_now += diff;
                stats.saved_tokens_total += diff;
                stats.pruned_logs += 1;
            }
        }
    }
    saved_now
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionResult {
    pub before_tokens: u64,
    pub after_tokens: u64,
    pub handoff_summary: String,
}

/// Structured `/compact` handoff generator preserving goal, modified files, findings, and next step.
pub fn compact_conversation(
    messages: &[TurnMessage],
    modified_files: &[String],
    open_todos: &[String],
) -> CompactionResult {
    let before_tokens: u64 = messages.iter().map(|m| estimate_tokens(&m.content)).sum();
    let goal = messages
        .first()
        .map(|m| m.content.chars().take(240).collect::<String>())
        .unwrap_or_else(|| "Active engineering session".to_string());
    let summary = format!(
        "## Compacted Handoff Summary\n- **Primary Goal**: {goal}\n- **Modified Files ({})**: {}\n- **Open Todos ({})**: {}\n- **Messages Compacted**: {}\n",
        modified_files.len(),
        if modified_files.is_empty() { "none".to_string() } else { modified_files.join(", ") },
        open_todos.len(),
        if open_todos.is_empty() { "none".to_string() } else { open_todos.join("; ") },
        messages.len()
    );
    let after_tokens = estimate_tokens(&summary);
    CompactionResult {
        before_tokens,
        after_tokens,
        handoff_summary: summary,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLedgerRow {
    pub project: String,
    pub model_id: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub saved_tokens: u64,
}

pub fn export_usage_csv(rows: &[UsageLedgerRow]) -> String {
    let mut out = String::from("project,model_id,input_tokens,output_tokens,saved_tokens\n");
    for r in rows {
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            r.project, r.model_id, r.input_tokens, r.output_tokens, r.saved_tokens
        ));
    }
    out
}
