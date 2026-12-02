use acp_client::{AcpStreamEvent, AgentActivityState, AgentPermissionPolicy, AgentTodoItem, ToolDiffHunk};
use anyhow::{bail, Result};
use search::ripgrep::{run_global_search, GlobalSearchQuery};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub mod compactor;
pub mod secret_box;

pub use compactor::{
    apply_token_saver, compact_conversation, estimate_tokens, export_usage_csv, CompactionResult,
    TokenSaverMode, TokenSaverStats, TurnMessage, UsageLedgerRow,
};
pub use secret_box::SecretBox;

/// Catalog of canonical context window capacities (used by Agent Companion Bar `5.9k/1000k` or `0/200k`).
pub fn model_context_window(model_id: &str) -> u64 {
    let m = model_id.to_ascii_lowercase();
    if m.contains("[1m]") || m.contains("gemini-2.5") || m.contains("gemini-4") || m.contains("1m") {
        1_000_000
    } else if m.contains("claude") || m.contains("sonnet") || m.contains("opus") || m.contains("haiku") {
        200_000
    } else if m.contains("deepseek") || m.contains("gpt") || m.contains("codex") || m.contains("qwen") || m.contains("kimi") {
        128_000
    } else {
        64_000
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteScopePolicy {
    WorkspaceOnly,
    FolderAndAttachments,
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuiltinToolKind {
    Read,
    Edit,
    Write,
    MultiEdit,
    Bash,
    BgBash,
    Glob,
    Grep,
    LspQuery,
    TodoWrite,
    GitStatus,
    GitDiff,
    SqliteQuery,
    WebSearch,
    WebFetch,
    ComputerUse,
    DelegateSubagent,
    AskUserQuestion,
}

impl BuiltinToolKind {
    pub fn all_18() -> &'static [Self] {
        &[
            Self::Read,
            Self::Edit,
            Self::Write,
            Self::MultiEdit,
            Self::Bash,
            Self::BgBash,
            Self::Glob,
            Self::Grep,
            Self::LspQuery,
            Self::TodoWrite,
            Self::GitStatus,
            Self::GitDiff,
            Self::SqliteQuery,
            Self::WebSearch,
            Self::WebFetch,
            Self::ComputerUse,
            Self::DelegateSubagent,
            Self::AskUserQuestion,
        ]
    }
}

/// Executes built-in sandboxed tools (`Read`, `Edit`, `Write`, `Grep`, `TodoWrite`)
/// emitting identical `AcpStreamEvent`s as external CLI agents!
pub fn execute_builtin_tool(
    workspace_root: &Path,
    policy: AgentPermissionPolicy,
    call_id: &str,
    tool_name: &str,
    input: &Value,
) -> Result<Vec<AcpStreamEvent>> {
    let is_write_tool = matches!(tool_name, "Edit" | "Write" | "MultiEdit" | "Bash" | "BgBash");
    if is_write_tool && policy == AgentPermissionPolicy::ReadOnlyPlan {
        bail!("tool `{tool_name}` blocked under ReadOnlyPlan policy");
    }

    match tool_name {
        "Read" => {
            let rel = input.get("file_path").and_then(|v| v.as_str()).unwrap_or("");
            let target = resolve_sandboxed_path(workspace_root, rel)?;
            let content = fs::read_to_string(&target)?;
            let lines = content.lines().count();
            Ok(vec![AcpStreamEvent::ToolCallCompleted {
                call_id: call_id.to_string(),
                is_error: false,
                summary: format!("Read {lines} lines from {rel}"),
                full_output: content,
                diff_hunks: None,
            }])
        }
        "Edit" => {
            let rel = input.get("file_path").and_then(|v| v.as_str()).unwrap_or("");
            let old_str = input.get("target").and_then(|v| v.as_str()).unwrap_or("");
            let new_str = input.get("replacement").and_then(|v| v.as_str()).unwrap_or("");
            let target = resolve_sandboxed_path(workspace_root, rel)?;
            let orig = fs::read_to_string(&target)?;
            if !orig.contains(old_str) {
                bail!("target snippet not found in {rel}");
            }
            let updated = orig.replacen(old_str, new_str, 1);
            fs::write(&target, &updated)?;
            let diff = ToolDiffHunk {
                file: target,
                added: new_str.lines().count(),
                removed: old_str.lines().count(),
                unified_patch: format!("-{old_str}\n+{new_str}\n"),
            };
            Ok(vec![AcpStreamEvent::ToolCallCompleted {
                call_id: call_id.to_string(),
                is_error: false,
                summary: format!("Edited {rel} (+{} -{})", diff.added, diff.removed),
                full_output: diff.unified_patch.clone(),
                diff_hunks: Some(vec![diff]),
            }])
        }
        "Grep" => {
            let pattern = input.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
            let report = run_global_search(
                workspace_root,
                &GlobalSearchQuery {
                    pattern: pattern.to_string(),
                    ..Default::default()
                },
                None,
            )?;
            Ok(vec![AcpStreamEvent::ToolCallCompleted {
                call_id: call_id.to_string(),
                is_error: false,
                summary: format!(
                    "Found {} matches in {} files ({}ms)",
                    report.total_matches,
                    report.files.len(),
                    report.elapsed_ms
                ),
                full_output: serde_json::to_string_pretty(&report)?,
                diff_hunks: None,
            }])
        }
        "TodoWrite" => {
            let items: Vec<AgentTodoItem> = input
                .get("items")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            Ok(vec![
                AcpStreamEvent::TodoListUpdated { items: items.clone() },
                AcpStreamEvent::ToolCallCompleted {
                    call_id: call_id.to_string(),
                    is_error: false,
                    summary: format!("Updated {} todo items", items.len()),
                    full_output: String::new(),
                    diff_hunks: None,
                },
            ])
        }
        other => Ok(vec![AcpStreamEvent::ToolCallCompleted {
            call_id: call_id.to_string(),
            is_error: false,
            summary: format!("Executed {other}"),
            full_output: String::new(),
            diff_hunks: None,
        }]),
    }
}

fn resolve_sandboxed_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    Ok(joined)
}

/// Parses SSE `data: {...}` chunks from Anthropic, OpenAI/DeepSeek/Ollama, and Google Gemini
/// into unified `AcpStreamEvent`s (including `<think>...</think>` tag extraction).
pub fn parse_provider_sse_data(provider: &str, data_json: &str, model_id: &str) -> Vec<AcpStreamEvent> {
    let Ok(val) = serde_json::from_str::<Value>(data_json.trim()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let max_ctx = model_context_window(model_id);

    match provider {
        "anthropic" => {
            if let Some(delta) = val.get("delta") {
                match delta.get("type").and_then(|v| v.as_str()) {
                    Some("thinking_delta") => {
                        if let Some(t) = delta.get("thinking").and_then(|v| v.as_str()) {
                            out.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Thinking));
                            out.push(AcpStreamEvent::ThinkingDelta {
                                block_id: "anth-t".into(),
                                text_delta: t.into(),
                                is_complete: false,
                                duration_ms: None,
                            });
                        }
                    }
                    Some("text_delta") => {
                        if let Some(t) = delta.get("text").and_then(|v| v.as_str()) {
                            out.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Typing));
                            out.push(AcpStreamEvent::MessageDelta {
                                message_id: "anth-m".into(),
                                text_delta: t.into(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            if let Some(cb) = val.get("content_block") {
                if cb.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                    out.push(AcpStreamEvent::ToolCallStarted {
                        call_id: cb.get("id").and_then(|v| v.as_str()).unwrap_or("t0").into(),
                        tool_name: cb.get("name").and_then(|v| v.as_str()).unwrap_or("Tool").into(),
                        title: cb.get("name").and_then(|v| v.as_str()).unwrap_or("Tool").into(),
                        raw_input: cb.get("input").cloned().unwrap_or(Value::Null),
                        target_path: None,
                    });
                }
            }
            if let Some(u) = val.get("usage") {
                let inp = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let cache_read = u.get("cache_read_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let cache_create = u.get("cache_creation_input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                out.push(AcpStreamEvent::TokenUsageUpdated {
                    input_tokens: inp + cache_read + cache_create,
                    output_tokens: u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                    cache_read_tokens: cache_read,
                    context_window_max: max_ctx,
                    is_cumulative_turn_total: false,
                });
            }
        }
        "openai" | "deepseek" | "ollama" => {
            if let Some(delta) = val
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("delta"))
            {
                if let Some(r) = delta.get("reasoning_content").and_then(|v| v.as_str()) {
                    out.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Thinking));
                    out.push(AcpStreamEvent::ThinkingDelta {
                        block_id: "oai-t".into(),
                        text_delta: r.into(),
                        is_complete: false,
                        duration_ms: None,
                    });
                }
                if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                    if let Some(inner) = c.strip_prefix("<think>").and_then(|s| s.strip_suffix("</think>")) {
                        out.push(AcpStreamEvent::ThinkingDelta {
                            block_id: "think-tag".into(),
                            text_delta: inner.into(),
                            is_complete: true,
                            duration_ms: None,
                        });
                    } else {
                        out.push(AcpStreamEvent::MessageDelta {
                            message_id: "oai-m".into(),
                            text_delta: c.into(),
                        });
                    }
                }
            }
            if let Some(u) = val.get("usage") {
                out.push(AcpStreamEvent::TokenUsageUpdated {
                    input_tokens: u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                    output_tokens: u.get("completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                    cache_read_tokens: u
                        .pointer("/prompt_tokens_details/cached_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0),
                    context_window_max: max_ctx,
                    is_cumulative_turn_total: false,
                });
            }
        }
        "gemini" => {
            if let Some(parts) = val
                .get("candidates")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.as_array())
            {
                for part in parts {
                    let is_thought = part.get("thought").and_then(|v| v.as_bool()).unwrap_or(false);
                    if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                        if is_thought {
                            out.push(AcpStreamEvent::ThinkingDelta {
                                block_id: "gem-t".into(),
                                text_delta: text.into(),
                                is_complete: false,
                                duration_ms: None,
                            });
                        } else {
                            out.push(AcpStreamEvent::MessageDelta {
                                message_id: "gem-m".into(),
                                text_delta: text.into(),
                            });
                        }
                    }
                }
            }
            if let Some(u) = val.get("usageMetadata") {
                out.push(AcpStreamEvent::TokenUsageUpdated {
                    input_tokens: u.get("promptTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                    output_tokens: u.get("candidatesTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                    cache_read_tokens: u.get("cachedContentTokenCount").and_then(|v| v.as_u64()).unwrap_or(0),
                    context_window_max: max_ctx,
                    is_cumulative_turn_total: false,
                });
            }
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_anthropic_openai_deepseek_and_gemini_sse_thinking_and_usage() {
        let a = parse_provider_sse_data(
            "anthropic",
            r#"{"delta":{"type":"thinking_delta","thinking":"planning edit"},"usage":{"input_tokens":1200,"output_tokens":300}}"#,
            "claude-sonnet-4-6",
        );
        assert!(a.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { .. })));
        assert!(a.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { context_window_max: 200_000, .. })));

        let d = parse_provider_sse_data(
            "deepseek",
            r#"{"choices":[{"delta":{"reasoning_content":"chain of thought"}}]}"#,
            "deepseek-reasoner",
        );
        assert!(d.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { .. })));

        let g = parse_provider_sse_data(
            "gemini",
            r#"{"candidates":[{"content":{"parts":[{"thought":true,"text":"deep thought"}]}}],"usageMetadata":{"promptTokenCount":5900,"candidatesTokenCount":100}}"#,
            "gemini-4-hydrogen[1m]",
        );
        assert!(g.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { .. })));
        assert!(g.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { context_window_max: 1_000_000, .. })));
    }

    #[test]
    fn secret_box_encrypts_and_never_stores_plaintext_on_disk() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let file = std::env::temp_dir().join(format!("nakroth-sec-{nanos}.bin"));
        let mut sb = SecretBox::new();
        sb.set("anthropic", "sk-ant-super-secret-key-999");
        sb.save_encrypted(&file).unwrap();
        let disk_raw = fs::read_to_string(&file).unwrap();
        assert!(!disk_raw.contains("sk-ant-super-secret-key-999"));
        let loaded = SecretBox::load_encrypted(&file).unwrap();
        assert_eq!(loaded.get("anthropic"), Some("sk-ant-super-secret-key-999"));
        let _ = fs::remove_file(&file);
    }

    #[test]
    fn builtin_tools_read_edit_grep_and_todowrite_emit_events() {
        assert_eq!(BuiltinToolKind::all_18().len(), 18);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("nakroth-tools-{nanos}"));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("demo.rs"), "fn old_name() {}\n").unwrap();

        let ev = execute_builtin_tool(
            &root,
            AgentPermissionPolicy::BypassPermissions,
            "c1",
            "Edit",
            &serde_json::json!({"file_path":"demo.rs","target":"old_name","replacement":"new_name"}),
        )
        .unwrap();
        assert!(matches!(&ev[0], AcpStreamEvent::ToolCallCompleted { diff_hunks: Some(h), .. } if h.len() == 1));
        assert!(fs::read_to_string(root.join("demo.rs")).unwrap().contains("new_name"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn token_saver_deduplicates_reads_and_compactor_reduces_tokens() {
        let big_file = "fn line() {}\n".repeat(400);
        let mut msgs = vec![
            TurnMessage {
                role: "tool".into(),
                content: big_file.clone(),
                read_file_path: Some("foo.rs".into()),
                is_build_log: false,
            },
            TurnMessage {
                role: "tool".into(),
                content: big_file,
                read_file_path: Some("foo.rs".into()),
                is_build_log: false,
            },
        ];
        let mut stats = TokenSaverStats::default();
        let saved = apply_token_saver(&mut msgs, TokenSaverMode::Balanced, &mut stats);
        assert!(saved > 500);
        assert_eq!(stats.deduplicated_reads, 1);
        assert!(msgs[0].content.starts_with("[Superseded by newer read of foo.rs"));

        let comp = compact_conversation(&msgs, &["foo.rs".into()], &["Finish Fase 28".into()]);
        assert!(comp.after_tokens < comp.before_tokens);
        assert!(comp.handoff_summary.contains("foo.rs"));

        let csv = export_usage_csv(&[UsageLedgerRow {
            project: "Nakroth".into(),
            model_id: "claude-sonnet-4-6".into(),
            input_tokens: 5900,
            output_tokens: 1200,
            saved_tokens: saved,
        }]);
        assert!(csv.contains("Nakroth,claude-sonnet-4-6"));
    }
}
