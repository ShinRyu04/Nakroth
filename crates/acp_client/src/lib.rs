pub mod sync;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Canonical Agent Provider Kind (Contract 2.2)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentProviderKind {
    ClaudeCodeCli,
    AntigravityCli,
    CodexCli,
    OpenCodeCli,
    GitHubCopilotCli,
    HermesCli,
    OmpCli,
    PiCli,
    GeminiCli,
    QwenCodeCli,
    KimiCli,
    GrokCli,
    GooseCli,
    AiderCli,
    CursorAgentCli,
    DshTuiCli,
    CustomAcpCommand {
        name: String,
        command: String,
        args: Vec<String>,
    },
    NativeAnthropic,
    NativeOpenAi,
    NativeGemini,
    NativeDeepSeek,
    NativeOllamaLocal,
    NativeCustomOpenAiCompatible {
        base_url: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentPermissionPolicy {
    AskOnWriteAndExec,
    AcceptEdits,
    ReadOnlyPlan,
    Auto,
    BypassPermissions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentActivityState {
    Idle,
    Thinking,
    Typing,
    ExecutingTool,
    WaitingApproval,
    ErrorWarning,
    Celebrating,
    Compacting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTodoItem {
    pub id: String,
    pub content: String,
    pub status: String, // pending | in_progress | completed
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDiffHunk {
    pub file: PathBuf,
    pub added: usize,
    pub removed: usize,
    pub unified_patch: String,
}

/// Return an explicitly advertised capacity in a model identifier, or 0 when unknown.
/// Provider-reported context windows take precedence over this fallback.
pub fn infer_context_window_for_model(model: &str) -> u64 {
    let m = model.trim().to_ascii_lowercase();
    if m.contains("[1m]") || m.contains("[1000k]") {
        return 1_000_000;
    }
    // Claude Code's documented effective defaults, before result.modelUsage arrives.
    // Unknown gateway IDs must remain unknown; their model name does not prove a limit.
    if m.starts_with("claude-") {
        if m.starts_with("claude-sonnet-5")
            || m.starts_with("claude-opus-4-7")
            || m.starts_with("claude-haiku-5-5")
            || m.starts_with("claude-fable-")
        {
            return 1_000_000;
        }
        if m.starts_with("claude-sonnet-4-6") || m.starts_with("claude-opus-4-6") {
            return 200_000;
        }
    }
    0
}

fn extract_context_window_from_json(val: &serde_json::Value) -> u64 {
    if let Some(cw) = val
        .get("contextWindow")
        .or_else(|| val.get("context_window_max"))
        .or_else(|| val.get("context_window"))
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
    {
        return cw;
    }
    // Claude can report several models in one result. Only use the active model,
    // or the sole entry; choosing the first map entry assigns another model's limit.
    if let Some(mu) = val.get("modelUsage").and_then(|v| v.as_object()) {
        let active = val.get("model")
            .or_else(|| val.pointer("/message/model"))
            .and_then(|v| v.as_str());
        let matching = active.and_then(|model| mu.get(model).map(|entry| (model, entry)));
        let sole = (mu.len() == 1).then(|| mu.iter().next()).flatten()
            .map(|(model, entry)| (model.as_str(), entry));
        if let Some((model, entry)) = matching.or(sole) {
            let cw = entry.get("contextWindow")
                .or_else(|| entry.get("context_window"))
                .and_then(|v| v.as_u64()).unwrap_or(0);
            if cw > 0 { return cw; }
            return infer_context_window_for_model(model);
        }
    }
    if let Some(cw) = val
        .get("usage")
        .and_then(|u| u.get("contextWindow").or_else(|| u.get("context_window")))
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
    {
        return cw;
    }
    if let Some(model_str) = val
        .get("model")
        .or_else(|| val.pointer("/message/model"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return infer_context_window_for_model(model_str);
    }
    0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AcpStreamEvent {
    SessionStarted {
        session_id: String,
        model: String,
        cwd: PathBuf,
    },
    ActivityStateChanged(AgentActivityState),
    ThinkingDelta {
        block_id: String,
        text_delta: String,
        is_complete: bool,
        duration_ms: Option<u64>,
    },
    MessageDelta {
        message_id: String,
        text_delta: String,
    },
    ToolCallStarted {
        call_id: String,
        tool_name: String,
        title: String,
        raw_input: serde_json::Value,
        target_path: Option<PathBuf>,
    },
    ToolCallStreaming {
        call_id: String,
        partial_output: String,
    },
    ToolCallCompleted {
        call_id: String,
        is_error: bool,
        summary: String,
        full_output: String,
        diff_hunks: Option<Vec<ToolDiffHunk>>,
    },
    PermissionRequested {
        request_id: String,
        tool_name: String,
        command_or_path: String,
        reason: String,
    },
    TodoListUpdated {
        items: Vec<AgentTodoItem>,
    },
    TokenUsageUpdated {
        input_tokens: u64,
        output_tokens: u64,
        cache_read_tokens: u64,
        context_window_max: u64,
        /// `true` for turn-end cumulative billing summaries (`result`, `turn.completed`, ACP `stopReason`),
        /// `false` for live single-API-call context window occupancy (`assistant`, `step_update`, `usage_update`, BYOK).
        #[serde(default)]
        is_cumulative_turn_total: bool,
    },
    CompactionCompleted {
        before_tokens: u64,
        after_tokens: u64,
        summary: String,
    },
    TurnCompleted {
        stop_reason: String,
        total_duration_ms: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadinessStatus {
    Ready(PathBuf),
    NotInstalled,
    NeedsLogin(PathBuf),
    Misconfigured(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliConnectorSpec {
    pub kind: AgentProviderKind,
    pub display_name: String,
    pub binary_name: String,
    pub icon_asset: String,
    pub default_args: Vec<String>,
    pub default_models: Vec<String>,
    pub install_command: String,
}

pub fn builtin_cli_connectors() -> Vec<CliConnectorSpec> {
    vec![
        CliConnectorSpec {
            kind: AgentProviderKind::ClaudeCodeCli,
            display_name: "Claude Code".into(),
            binary_name: "claude".into(),
            icon_asset: "fluxicon/brand-claude.svg".into(),
            default_args: vec!["--output-format".into(), "stream-json".into(), "--verbose".into()],
            default_models: vec![
                "claude-sonnet-4-6".into(),
                "claude-opus-4-6".into(),
                "agy-cli/gemini-4-hydrogen[1m] (sonnet)".into(),
            ],
            install_command: "npm install -g @anthropic-ai/claude-code".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::AntigravityCli,
            display_name: "Google Antigravity".into(),
            binary_name: "agy".into(),
            icon_asset: "fluxicon/sparkles.svg".into(),
            default_args: vec!["acp".into()],
            default_models: vec![
                "agy-cli/gemini-4-neon[1m]".into(),
                "agy-cli/gemini-4-hydrogen[1m]".into(),
            ],
            install_command: "Install Antigravity CLI (agy)".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::CodexCli,
            display_name: "Codex CLI".into(),
            binary_name: "codex".into(),
            icon_asset: "fluxicon/code.svg".into(),
            default_args: vec!["--json".into()],
            default_models: vec!["gpt-5.3-codex".into(), "o3".into()],
            install_command: "npm install -g @openai/codex".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::OpenCodeCli,
            display_name: "OpenCode".into(),
            binary_name: "opencode".into(),
            icon_asset: "fluxicon/brand-opencode.svg".into(),
            default_args: vec!["acp".into()],
            default_models: vec!["default".into()],
            install_command: "npm install -g opencode-ai".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::GitHubCopilotCli,
            display_name: "GitHub Copilot".into(),
            binary_name: "gh".into(),
            icon_asset: "brands/copilot.png".into(),
            default_args: vec!["copilot".into()],
            default_models: vec!["copilot-agent".into()],
            install_command: "gh extension install github/gh-copilot".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::HermesCli,
            display_name: "Hermes Agent".into(),
            binary_name: "hermes".into(),
            icon_asset: "brands/hermes.png".into(),
            default_args: vec!["--cli".into()],
            default_models: vec!["hermes-default".into()],
            install_command: "Install Hermes Agent (hermes)".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::OmpCli,
            display_name: "Oh My Pi (OMP)".into(),
            binary_name: "omp".into(),
            icon_asset: "brands/omp.png".into(),
            default_args: vec![],
            default_models: vec!["default".into()],
            install_command: "bun install -g @oh-my-pi/cli".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::PiCli,
            display_name: "Pi Coding Agent".into(),
            binary_name: "pi".into(),
            icon_asset: "brands/pi.png".into(),
            default_args: vec![],
            default_models: vec!["default".into()],
            install_command: "npm install -g @mariozechner/pi-coding-agent".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::GeminiCli,
            display_name: "Gemini CLI".into(),
            binary_name: "gemini".into(),
            icon_asset: "brands/gemini.png".into(),
            default_args: vec!["--output-format".into(), "stream-json".into()],
            default_models: vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()],
            install_command: "npm install -g @google/gemini-cli".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::QwenCodeCli,
            display_name: "Qwen Code".into(),
            binary_name: "qwen".into(),
            icon_asset: "brands/qwen.png".into(),
            default_args: vec!["--json".into()],
            default_models: vec!["qwen3-coder-plus".into()],
            install_command: "npm install -g @qwen-code/qwen-code".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::KimiCli,
            display_name: "Kimi CLI".into(),
            binary_name: "kimi".into(),
            icon_asset: "brands/kimi.png".into(),
            default_args: vec!["--json".into()],
            default_models: vec!["kimi-k2".into()],
            install_command: "pip install kimi-cli".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::GrokCli,
            display_name: "Grok CLI".into(),
            binary_name: "grok".into(),
            icon_asset: "brands/grok.png".into(),
            default_args: vec!["--json".into()],
            default_models: vec!["grok-code-fast".into()],
            install_command: "npm install -g @xai/grok-cli".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::GooseCli,
            display_name: "Goose".into(),
            binary_name: "goose".into(),
            icon_asset: "brands/goose.png".into(),
            default_args: vec!["session".into()],
            default_models: vec!["default".into()],
            install_command: "Install Block Goose CLI".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::AiderCli,
            display_name: "Aider".into(),
            binary_name: "aider".into(),
            icon_asset: "fluxicon/square-terminal.svg".into(),
            default_args: vec![],
            default_models: vec!["default".into()],
            install_command: "pip install aider-chat".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::CursorAgentCli,
            display_name: "Cursor Agent".into(),
            binary_name: "cursor-agent".into(),
            icon_asset: "brands/cursor.png".into(),
            default_args: vec![],
            default_models: vec!["default".into()],
            install_command: "curl https://cursor.com/install -fsS | bash".into(),
        },
        CliConnectorSpec {
            kind: AgentProviderKind::DshTuiCli,
            display_name: "DSH TUI (3 Kernels)".into(),
            binary_name: "dsh-tui".into(),
            icon_asset: "fluxicon/square-terminal.svg".into(),
            default_args: vec!["-p".into(), "--output-format".into(), "stream-json".into()],
            default_models: vec![
                "backend:dsh".into(),
                "backend:claude".into(),
                "backend:codex".into(),
                "deepseek-chat".into(),
                "deepseek-reasoner".into(),
            ],
            install_command: "npm install -g @deepseek-ai/dsh @deepseek-harness-tui/dsh-tui".into(),
        },
    ]
}

fn extra_cli_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
    {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
        dirs.push(home.join(".hermes").join("bin"));
        dirs.push(home.join(".opencode").join("bin"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        dirs.push(appdata.join("npm"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("agy").join("bin"));
        dirs.push(local.join("hermes").join("bin"));
        dirs.push(local.join("openhop").join("bin"));
        dirs.push(
            local
                .join("Programs")
                .join("Microsoft VS Code")
                .join("bin")
                .join("copilot-shim"),
        );
    }
    if let Some(pf) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
        dirs.push(pf.join("GitHub CLI"));
    }
    dirs
}

pub fn probe_cli_readiness(binary_name: &str) -> ReadinessStatus {
    let exts: &[&str] = if cfg!(windows) {
        // Prefer native `.exe`, then `.ps1` over `.cmd`/`.bat` so npm shims avoid `cmd.exe /C`
        // newline truncation, metacharacter injection, and the 8191-char argument limit.
        &[".exe", ".ps1", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for ext in exts {
                let candidate = dir.join(format!("{binary_name}{ext}"));
                if candidate.is_file() {
                    return ReadinessStatus::Ready(candidate);
                }
            }
        }
    }
    for dir in extra_cli_search_dirs() {
        for ext in exts {
            let candidate = dir.join(format!("{binary_name}{ext}"));
            if candidate.is_file() {
                return ReadinessStatus::Ready(candidate);
            }
        }
    }
    if binary_name == "gh" {
        if let ReadinessStatus::Ready(p) = probe_cli_readiness("copilot") {
            return ReadinessStatus::Ready(p);
        }
    }
    if binary_name == "dsh-tui" {
        if let ReadinessStatus::Ready(p) = probe_cli_readiness("dst") {
            return ReadinessStatus::Ready(p);
        }
    }
    ReadinessStatus::NotInstalled
}

pub fn probe_all_connectors() -> Vec<(CliConnectorSpec, ReadinessStatus)> {
    builtin_cli_connectors()
        .into_iter()
        .map(|spec| {
            let status = probe_cli_readiness(&spec.binary_name);
            (spec, status)
        })
        .collect()
}

fn format_smart_tool_title(tool_name: &str, raw_input: &serde_json::Value) -> (String, Option<PathBuf>) {
    let path_str = raw_input
        .get("file_path")
        .or_else(|| raw_input.get("path"))
        .or_else(|| raw_input.get("notebook_path"))
        .and_then(|v| v.as_str());
    let target_path = path_str.map(PathBuf::from);

    let detail = if let Some(cmd) = raw_input.get("command").and_then(|v| v.as_str()) {
        cmd.lines().next().unwrap_or(cmd).chars().take(72).collect::<String>()
    } else if let Some(p) = path_str {
        let short = PathBuf::from(p)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| p.to_string());
        short
    } else if let Some(pat) = raw_input.get("pattern").and_then(|v| v.as_str()) {
        pat.chars().take(60).collect::<String>()
    } else if let Some(q) = raw_input.get("query").or_else(|| raw_input.get("url")).and_then(|v| v.as_str()) {
        q.chars().take(60).collect::<String>()
    } else if let Some(desc) = raw_input.get("description").and_then(|v| v.as_str()) {
        desc.chars().take(60).collect::<String>()
    } else {
        String::new()
    };

    let title = if detail.is_empty() {
        tool_name.to_string()
    } else {
        format!("{tool_name} · {detail}")
    };
    (title, target_path)
}

/// Only surface patches that were actually returned by the provider.
pub fn tool_diff_from_output(output: &str) -> Option<Vec<ToolDiffHunk>> {
    let mut hunks = Vec::new();
    let mut current = String::new();
    for line in output.lines() {
        if line.starts_with("diff --git ") && !current.is_empty() {
            if let Some(hunk) = parse_tool_patch(&current) { hunks.push(hunk); }
            current.clear();
        }
        if line.starts_with("diff --git ") || !current.is_empty() || line.starts_with("--- ") {
            current.push_str(line);
            current.push('\n');
        }
    }
    if let Some(hunk) = parse_tool_patch(&current) { hunks.push(hunk); }
    (!hunks.is_empty()).then_some(hunks)
}

fn parse_tool_patch(patch: &str) -> Option<ToolDiffHunk> {
    if !patch.lines().any(|line| line.starts_with("@@ ")) { return None; }
    let file = patch.lines().find_map(|line| line.strip_prefix("+++ b/"))
        .or_else(|| patch.lines().find_map(|line| line.strip_prefix("--- a/")))
        .or_else(|| patch.lines().find_map(|line| line.strip_prefix("+++ ")))?;
    if file == "/dev/null" || file.trim().is_empty() { return None; }
    let added = patch.lines().filter(|line| line.starts_with('+') && !line.starts_with("+++")).count();
    let removed = patch.lines().filter(|line| line.starts_with('-') && !line.starts_with("---")).count();
    Some(ToolDiffHunk { file: PathBuf::from(file), added, removed, unified_patch: patch.to_string() })
}

fn summarize_tool_output(raw: &str, is_error: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return if is_error {
            "Tool returned an error".to_string()
        } else {
            "Done".to_string()
        };
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    let first = lines.first().copied().unwrap_or("").trim();
    let preview: String = first.chars().take(100).collect();
    if lines.len() > 1 {
        format!("{preview}  ({} lines)", lines.len())
    } else {
        preview
    }
}

fn extract_tool_result_text(content: Option<&serde_json::Value>) -> String {
    let Some(c) = content else {
        return String::new();
    };
    if let Some(s) = c.as_str() {
        return s.to_string();
    }
    if let Some(arr) = c.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                parts.push(t.to_string());
            } else if let Some(s) = item.as_str() {
                parts.push(s.to_string());
            }
        }
        return parts.join("\n");
    }
    c.to_string()
}

/// Extracts real agent Todo/Plan items from Claude Code (`TodoWrite`, `TaskCreate`, `TaskUpdate`),
/// Codex (`update_plan`), OpenCode (`todowrite`), or Antigravity (`update_steps`) tool payloads so Nakroth's Todo UI stays synced!
pub fn extract_todo_items_from_tool(
    tool_name: &str,
    raw_input: &serde_json::Value,
) -> Option<Vec<AgentTodoItem>> {
    let lower = tool_name.to_ascii_lowercase();
    if !matches!(
        lower.as_str(),
        "todowrite"
            | "todo_write"
            | "update_plan"
            | "update_steps"
            | "taskcreate"
            | "taskupdate"
            | "write_todos"
    ) {
        return None;
    }
    let arr = raw_input
        .get("todos")
        .or_else(|| raw_input.get("steps"))
        .or_else(|| raw_input.get("plan"))
        .or_else(|| raw_input.get("items"))
        .or_else(|| raw_input.get("tasks"))
        .and_then(|v| v.as_array());
    if let Some(arr) = arr {
        let mut out = Vec::new();
        for (idx, it) in arr.iter().enumerate() {
            let content = it
                .get("content")
                .or_else(|| it.get("step"))
                .or_else(|| it.get("subject"))
                .or_else(|| it.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if content.is_empty() {
                continue;
            }
            let status = it
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("pending")
                .to_string();
            let id = it
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("agent-todo-{}", idx + 1));
            out.push(AgentTodoItem { id, content, status });
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    if lower == "taskcreate" || lower == "taskupdate" {
        let subject = raw_input
            .get("subject")
            .or_else(|| raw_input.get("description"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !subject.is_empty() {
            let status = raw_input
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("pending")
                .to_string();
            let id = raw_input
                .get("taskId")
                .or_else(|| raw_input.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("task-1")
                .to_string();
            return Some(vec![AgentTodoItem {
                id,
                content: subject,
                status,
            }]);
        }
    }
    None
}

pub fn turn_stop_failed(reason: &str) -> bool {
    let reason = reason.trim().to_ascii_lowercase();
    reason == "max_steps" || ["error", "fail", "cancel", "abort", "timeout", "interrupt"]
        .iter().any(|marker| reason.contains(marker))
}

pub fn codex_advisory(message: &str) -> bool {
    let normalized = message.trim().to_ascii_lowercase();
    let text = normalized.strip_prefix("warning: ").unwrap_or(&normalized);
    let header = "codex is ignoring 1 unrecognized configuration setting. check for typos or deprecated settings.";
    let text = text.strip_prefix(header).map(str::trim).unwrap_or(text);
    let text = text.strip_prefix("user (").and_then(|s| s.split_once("config.toml):"))
        .filter(|(path, _)| !path.contains(['\r','\n']))
        .map_or(text, |(_, warning)| warning.trim());
    if text.contains(['\n', '\r']) || ["failed", "failure", "error", "invalid", "denied", "timed out"]
        .iter().any(|word| text.contains(word)) {
        return false;
    }
    let key = text.trim_start_matches(['\'', '"', '`']);
    key.strip_prefix("features.rmcp_client").is_some_and(|suffix| {
        suffix.trim_start_matches(['\'', '"', '`']).starts_with(" is ignored")
    }) || text.starts_with("running async sessionend hook synchronously")
}

/// Parses one JSONL/ACP wire line from Claude Code (`--output-format stream-json --verbose`),
/// Codex (`exec --json`), OpenCode (`--format json`), or Gemini CLI into strongly-typed `AcpStreamEvent`s.
pub fn parse_acp_jsonl_line(line: &str) -> Vec<AcpStreamEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return Vec::new();
    };
    let mut events = Vec::new();

    // Standard ACP JSON-RPC 2.0 (`agy acp --stdio`, Kybern ACP drivers, Codex app-server)
    if val.get("jsonrpc").and_then(|v| v.as_str()) == Some("2.0") {
        if let Some(method) = val.get("method").and_then(|v| v.as_str()) {
            let params = val.get("params").unwrap_or(&serde_json::Value::Null);
            match method {
                "session/update" => {
                    if let Some(upd) = params.get("update") {
                        let kind = upd
                            .get("sessionUpdate")
                            .or_else(|| upd.get("type"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        match kind {
                            "agent_thought_chunk" => {
                                let txt = upd
                                    .get("content")
                                    .and_then(|c| c.get("text"))
                                    .or_else(|| upd.get("text"))
                                    .or_else(|| upd.get("delta"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::ActivityStateChanged(
                                        AgentActivityState::Thinking,
                                    ));
                                    events.push(AcpStreamEvent::ThinkingDelta {
                                        block_id: "acp-t0".into(),
                                        text_delta: txt,
                                        is_complete: false,
                                        duration_ms: None,
                                    });
                                }
                            }
                            "agent_message_chunk" => {
                                let txt = upd
                                    .get("content")
                                    .and_then(|c| c.get("text"))
                                    .or_else(|| upd.get("text"))
                                    .or_else(|| upd.get("delta"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::ActivityStateChanged(
                                        AgentActivityState::Typing,
                                    ));
                                    events.push(AcpStreamEvent::MessageDelta {
                                        message_id: "acp-m0".into(),
                                        text_delta: txt,
                                    });
                                }
                            }
                            "tool_call" => {
                                let call_id = upd
                                    .get("toolCallId")
                                    .or_else(|| upd.get("id"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("acp-c0")
                                    .to_string();
                                let tool_name = upd
                                    .get("kind")
                                    .or_else(|| upd.get("name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Tool")
                                    .to_string();
                                let raw_input = upd
                                    .get("rawInput")
                                    .cloned()
                                    .unwrap_or(serde_json::Value::Null);
                                let (mut title, mut target_path) =
                                    format_smart_tool_title(&tool_name, &raw_input);
                                if let Some(t) = upd
                                    .get("title")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                {
                                    title = t.to_string();
                                }
                                if target_path.is_none() {
                                    target_path = upd
                                        .get("locations")
                                        .and_then(|l| l.as_array())
                                        .and_then(|arr| arr.first())
                                        .and_then(|loc| loc.get("path"))
                                        .and_then(|p| p.as_str())
                                        .filter(|s| !s.trim().is_empty())
                                        .map(PathBuf::from);
                                }
                                if let Some(todos) = extract_todo_items_from_tool(&tool_name, &raw_input) {
                                    events.push(AcpStreamEvent::TodoListUpdated { items: todos });
                                }
                                events.push(AcpStreamEvent::ActivityStateChanged(
                                    AgentActivityState::ExecutingTool,
                                ));
                                events.push(AcpStreamEvent::ToolCallStarted {
                                    call_id: call_id.clone(),
                                    tool_name,
                                    title,
                                    raw_input,
                                    target_path,
                                });
                                let status = upd.get("status").and_then(|v| v.as_str()).unwrap_or("");
                                if matches!(status, "completed" | "failed" | "error") {
                                    let is_err = status != "completed";
                                    let full_output = extract_tool_result_text(
                                        upd.get("rawOutput").or_else(|| upd.get("content")),
                                    );
                                    events.push(AcpStreamEvent::ToolCallCompleted {
                                        call_id,
                                        is_error: is_err,
                                        summary: summarize_tool_output(&full_output, is_err),
                                        diff_hunks: tool_diff_from_output(&full_output),
                                        full_output,
                                    });
                                }
                            }
                            "tool_call_update" => {
                                let call_id = upd
                                    .get("toolCallId")
                                    .or_else(|| upd.get("id"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("acp-c0")
                                    .to_string();
                                let status = upd.get("status").and_then(|v| v.as_str()).unwrap_or("");
                                let full_output = extract_tool_result_text(
                                    upd.get("rawOutput").or_else(|| upd.get("content")),
                                );
                                if matches!(status, "completed" | "failed" | "error") {
                                    let is_err = status != "completed";
                                    events.push(AcpStreamEvent::ToolCallCompleted {
                                        call_id,
                                        is_error: is_err,
                                        summary: summarize_tool_output(&full_output, is_err),
                                        diff_hunks: tool_diff_from_output(&full_output),
                                        full_output,
                                    });
                                } else if !full_output.is_empty() {
                                    events.push(AcpStreamEvent::ToolCallStreaming {
                                        call_id,
                                        partial_output: full_output,
                                    });
                                }
                            }
                            "usage_update" => {
                                let used = upd.get("used").and_then(|v| v.as_u64()).unwrap_or(0);
                                let size = upd.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                                if used > 0 || size > 0 {
                                    events.push(AcpStreamEvent::TokenUsageUpdated {
                                        input_tokens: used,
                                        output_tokens: 0,
                                        cache_read_tokens: 0,
                                        context_window_max: size,
                                        is_cumulative_turn_total: false,
                                    });
                                }
                            }
                            "plan" => {
                                if let Some(entries) = upd.get("entries").and_then(|v| v.as_array()) {
                                    let mut items = Vec::new();
                                    for (idx, it) in entries.iter().enumerate() {
                                        let content = it
                                            .get("content")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .trim()
                                            .to_string();
                                        if !content.is_empty() {
                                            let status = it
                                                .get("status")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("pending")
                                                .to_string();
                                            items.push(AgentTodoItem {
                                                id: format!("acp-plan-{}", idx + 1),
                                                content,
                                                status,
                                            });
                                        }
                                    }
                                    if !items.is_empty() {
                                        events.push(AcpStreamEvent::TodoListUpdated { items });
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                // Codex app-server reports the live window and last request occupancy.
                "thread/tokenUsage/updated" => {
                    if let Some(usage) = params.get("tokenUsage") {
                        let used = usage.pointer("/last/totalTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let size = usage.get("modelContextWindow").and_then(|v| v.as_u64()).unwrap_or(0);
                        if used > 0 || size > 0 {
                            events.push(AcpStreamEvent::TokenUsageUpdated {
                                input_tokens: used, output_tokens: 0, cache_read_tokens: 0,
                                context_window_max: size, is_cumulative_turn_total: false,
                            });
                        }
                    }
                }
                "item/agentMessage/delta" => {
                    let delta = params
                        .get("delta")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !delta.is_empty() {
                        events.push(AcpStreamEvent::ActivityStateChanged(
                            AgentActivityState::Typing,
                        ));
                        events.push(AcpStreamEvent::MessageDelta {
                            message_id: params
                                .get("itemId")
                                .and_then(|v| v.as_str())
                                .unwrap_or("codex-m0")
                                .to_string(),
                            text_delta: delta,
                        });
                    }
                }
                "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                    let delta = params
                        .get("delta")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !delta.is_empty() {
                        events.push(AcpStreamEvent::ActivityStateChanged(
                            AgentActivityState::Thinking,
                        ));
                        events.push(AcpStreamEvent::ThinkingDelta {
                            block_id: params
                                .get("itemId")
                                .and_then(|v| v.as_str())
                                .unwrap_or("codex-t0")
                                .to_string(),
                            text_delta: delta,
                            is_complete: false,
                            duration_ms: None,
                        });
                    }
                }
                "turn/completed" => {
                    let reason = params.pointer("/turn/status").and_then(|v| v.as_str()).unwrap_or("end_turn");
                    let error = params.pointer("/turn/error/message").and_then(|v| v.as_str());
                    let failed = turn_stop_failed(reason) || error.is_some();
                    if let Some(message) = error {
                        events.push(AcpStreamEvent::Error {
                            code: "codex_turn_failed".into(), message: message.into(),
                        });
                    }
                    events.push(AcpStreamEvent::ActivityStateChanged(if failed {
                        AgentActivityState::ErrorWarning
                    } else {
                        AgentActivityState::Celebrating
                    }));
                    events.push(AcpStreamEvent::TurnCompleted {
                        stop_reason: if failed && !turn_stop_failed(reason) { "error" } else { reason }.into(),
                        total_duration_ms: 0,
                    });
                }
                _ => {}
            }
        } else if let Some(res) = val.get("result") {
            if let Some(sid) = res.get("sessionId").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let model = res
                    .pointer("/models/currentModelId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                events.push(AcpStreamEvent::SessionStarted {
                    session_id: sid.to_string(),
                    model,
                    cwd: PathBuf::new(),
                });
            }
            if let Some(stop_reason) = res.get("stopReason").and_then(|v| v.as_str()) {
                if let Some(usage) = res.get("usage") {
                    let inp = usage.get("inputTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let outp = usage.get("outputTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let cached = usage.get("cachedReadTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    if inp + outp + cached > 0 {
                        let effective_inp = if cached > 0 && inp >= cached {
                            inp
                        } else {
                            inp + cached
                        };
                        events.push(AcpStreamEvent::TokenUsageUpdated {
                            input_tokens: effective_inp,
                            output_tokens: outp,
                            cache_read_tokens: cached,
                            context_window_max: extract_context_window_from_json(usage),
                            is_cumulative_turn_total: true,
                        });
                    }
                }
                events.push(AcpStreamEvent::ActivityStateChanged(if turn_stop_failed(stop_reason) {
                    AgentActivityState::ErrorWarning
                } else {
                    AgentActivityState::Celebrating
                }));
                events.push(AcpStreamEvent::TurnCompleted {
                    stop_reason: stop_reason.to_string(),
                    total_duration_ms: 0,
                });
            }
        } else if let Some(err) = val.get("error") {
            let msg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("ACP JSON-RPC error")
                .to_string();
            events.push(AcpStreamEvent::Error {
                code: "acp_rpc_error".into(),
                message: msg,
            });
            events.push(AcpStreamEvent::TurnCompleted {
                stop_reason: "error".into(),
                total_duration_ms: 0,
            });
        }
        return events;
    }

    // Antigravity (`agy --output-format stream-json`) emits `{"event": "init" | "step_update" | "result", ...}`
    if let Some(agy_event) = val.get("event").and_then(|v| v.as_str()) {
        match agy_event {
            "init" => {
                let sid = val
                    .get("conversation_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cwd = val
                    .get("init")
                    .and_then(|i| i.get("cwd"))
                    .and_then(|v| v.as_str())
                    .map(PathBuf::from)
                    .unwrap_or_default();
                let model = val
                    .get("init")
                    .and_then(|i| i.get("model"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !sid.is_empty() {
                    events.push(AcpStreamEvent::SessionStarted {
                        session_id: sid,
                        model,
                        cwd,
                    });
                }
            }
            "step_update" => {
                if let Some(su) = val.get("step_update") {
                    let step_idx = su.get("step_index").and_then(|v| v.as_u64()).unwrap_or(0);
                    let state = su.get("state").and_then(|v| v.as_str()).unwrap_or("");
                    let step_type = su.get("step_type").and_then(|v| v.as_str()).unwrap_or("");
                    let is_err_state = state.eq_ignore_ascii_case("ERROR")
                        || state.eq_ignore_ascii_case("FAILED");
                    let is_done = state.eq_ignore_ascii_case("DONE") || is_err_state;
                    let dur_ms = su
                        .get("duration_seconds")
                        .and_then(|v| v.as_f64())
                        .map(|s| (s * 1000.0).round() as u64);

                    if let Some(usage) = su.get("usage") {
                        let input_tokens = usage.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let output_tokens = usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let cache_read = usage.get("cache_read_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        if input_tokens + output_tokens + cache_read > 0 {
                            let effective_inp = if cache_read > 0 && input_tokens >= cache_read {
                                input_tokens
                            } else {
                                input_tokens + cache_read
                            };
                            events.push(AcpStreamEvent::TokenUsageUpdated {
                                input_tokens: effective_inp,
                                output_tokens,
                                cache_read_tokens: cache_read,
                                context_window_max: extract_context_window_from_json(usage),
                                is_cumulative_turn_total: false,
                            });
                        }
                    }

                    if let Some(think) = su
                        .get("thinking_delta")
                        .or_else(|| su.get("thought_delta"))
                        .or_else(|| {
                            if step_type.contains("think") || step_type.contains("thought") {
                                su.get("text_delta").or_else(|| su.get("text"))
                            } else {
                                None
                            }
                        })
                        .and_then(|v| v.as_str())
                    {
                        if !think.is_empty() {
                            events.push(AcpStreamEvent::ThinkingDelta {
                                block_id: format!("agy-t-{step_idx}"),
                                text_delta: think.to_string(),
                                is_complete: is_done,
                                duration_ms: dur_ms,
                            });
                        }
                    }

                    let is_meta_step = matches!(
                        step_type,
                        "" | "user_input"
                            | "system_message"
                            | "ephemeral_message"
                            | "checkpoint"
                            | "metadata"
                            | "status"
                            | "init"
                    );
                    if step_type == "agent_response"
                        || step_type == "planner_response"
                        || step_type == "assistant_response"
                        || step_type == "model_response"
                        || step_type.contains("response")
                    {
                        if let Some(delta) = su
                            .get("text_delta")
                            .or_else(|| su.get("response"))
                            .and_then(|v| v.as_str())
                        {
                            if !delta.is_empty() {
                                events.push(AcpStreamEvent::ActivityStateChanged(
                                    AgentActivityState::Typing,
                                ));
                                events.push(AcpStreamEvent::MessageDelta {
                                    message_id: format!("agy-m-{step_idx}"),
                                    text_delta: delta.to_string(),
                                });
                            }
                        }
                    } else if step_type != "thought"
                        && !step_type.contains("think")
                        && !is_meta_step
                    {
                        let call_id = su
                            .get("call_id")
                            .or_else(|| su.get("step_id"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("agy-call-{step_idx}"));
                        let tool_name = su
                            .get("tool_name")
                            .or_else(|| su.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(step_type)
                            .to_string();
                        let raw_input = su
                            .get("input")
                            .or_else(|| su.get("args"))
                            .or_else(|| su.get("arguments"))
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        let (title, target_path) =
                            format_smart_tool_title(&tool_name, &raw_input);
                        events.push(AcpStreamEvent::ToolCallStarted {
                            call_id: call_id.clone(),
                            tool_name,
                            title,
                            raw_input,
                            target_path,
                        });
                        if is_done {
                            let full_output = su
                                .get("output")
                                .or_else(|| su.get("result"))
                                .or_else(|| su.get("text_delta"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let is_err = state.eq_ignore_ascii_case("ERROR")
                                || state.eq_ignore_ascii_case("FAILED")
                                || su.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
                            let summary = summarize_tool_output(&full_output, is_err);
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id,
                                is_error: is_err,
                                summary,
                                diff_hunks: tool_diff_from_output(&full_output),
                                full_output,
                            });
                        }
                    }
                }
            }
            "result" => {
                if let Some(res) = val.get("result") {
                    if let Some(sid) = res.get("conversation_id").and_then(|v| v.as_str()) {
                        if !sid.is_empty() {
                            events.push(AcpStreamEvent::SessionStarted {
                                session_id: sid.to_string(),
                                model: String::new(),
                                cwd: PathBuf::new(),
                            });
                        }
                    }
                    if let Some(usage) = res.get("usage") {
                        let input_tokens = usage.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let output_tokens = usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let cache_read = usage.get("cache_read_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        if input_tokens + output_tokens + cache_read > 0 {
                            let effective_inp = if cache_read > 0 && input_tokens >= cache_read {
                                input_tokens
                            } else {
                                input_tokens + cache_read
                            };
                            events.push(AcpStreamEvent::TokenUsageUpdated {
                                input_tokens: effective_inp,
                                output_tokens,
                                cache_read_tokens: cache_read,
                                context_window_max: extract_context_window_from_json(usage),
                                is_cumulative_turn_total: true,
                            });
                        }
                    }
                    let status = res.get("status").and_then(|v| v.as_str()).unwrap_or("SUCCESS");
                    if status.eq_ignore_ascii_case("ERROR") {
                        let err_msg = res
                            .get("error")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Antigravity turn failed")
                            .to_string();
                        events.push(AcpStreamEvent::Error {
                            code: "agy_error".into(),
                            message: err_msg,
                        });
                    }
                    let dur_ms = res
                        .get("duration_seconds")
                        .and_then(|v| v.as_f64())
                        .map(|s| (s * 1000.0).round() as u64)
                        .unwrap_or(0);
                    events.push(AcpStreamEvent::ActivityStateChanged(
                        AgentActivityState::Celebrating,
                    ));
                    events.push(AcpStreamEvent::TurnCompleted {
                        stop_reason: res
                            .get("finished_reason")
                            .or_else(|| res.get("status"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("end_turn")
                            .to_string(),
                        total_duration_ms: dur_ms,
                    });
                }
            }
            _ => {}
        }
        return events;
    }

    let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match kind {
        // Claude Code system init & live status events
        "system" => {
            if val.get("subtype").and_then(|v| v.as_str()) == Some("status") {
                events.push(AcpStreamEvent::ActivityStateChanged(
                    AgentActivityState::Thinking,
                ));
            }
            if let Some(sid) = val.get("session_id").and_then(|v| v.as_str()) {
                let model = val
                    .get("model")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cwd = val
                    .get("cwd")
                    .and_then(|v| v.as_str())
                    .map(PathBuf::from)
                    .unwrap_or_default();
                events.push(AcpStreamEvent::SessionStarted {
                    session_id: sid.to_string(),
                    model,
                    cwd,
                });
            }
        }
        // Claude Code `--include-partial-messages` real-time token & thinking deltas!
        "stream_event" => {
            if let Some(ev) = val.get("event") {
                let ev_type = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if ev_type == "content_block_delta" {
                    if let Some(delta) = ev.get("delta") {
                        match delta.get("type").and_then(|v| v.as_str()) {
                            Some("thinking_delta") => {
                                let txt = delta
                                    .get("thinking")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::ThinkingDelta {
                                        block_id: format!(
                                            "t-{}",
                                            ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0)
                                        ),
                                        text_delta: txt,
                                        is_complete: false,
                                        duration_ms: None,
                                    });
                                }
                            }
                            Some("text_delta") => {
                                let txt = delta
                                    .get("text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::MessageDelta {
                                        message_id: format!(
                                            "m-{}",
                                            ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0)
                                        ),
                                        text_delta: txt,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                } else if ev_type == "content_block_start" {
                    if let Some(cb) = ev.get("content_block") {
                        match cb.get("type").and_then(|v| v.as_str()) {
                            Some("thinking") => {
                                events.push(AcpStreamEvent::ActivityStateChanged(
                                    AgentActivityState::Thinking,
                                ));
                                events.push(AcpStreamEvent::ThinkingDelta {
                                    block_id: format!(
                                        "t-{}",
                                        ev.get("index").and_then(|v| v.as_u64()).unwrap_or(0)
                                    ),
                                    text_delta: String::new(),
                                    is_complete: false,
                                    duration_ms: None,
                                });
                            }
                            Some("tool_use") => {
                                let call_id = cb
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("c0")
                                    .to_string();
                                let tool_name = cb
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Tool")
                                    .to_string();
                                let raw_input = cb
                                    .get("input")
                                    .cloned()
                                    .unwrap_or(serde_json::Value::Null);
                                let (title, target_path) =
                                    format_smart_tool_title(&tool_name, &raw_input);
                                if let Some(todos) = extract_todo_items_from_tool(&tool_name, &raw_input) {
                                    events.push(AcpStreamEvent::TodoListUpdated { items: todos });
                                }
                                events.push(AcpStreamEvent::ToolCallStarted {
                                    call_id,
                                    tool_name,
                                    title,
                                    raw_input,
                                    target_path,
                                });
                            }
                            _ => {}
                        }
                    }
                } else if ev_type == "content_block_stop" {
                    events.push(AcpStreamEvent::ActivityStateChanged(
                        AgentActivityState::Typing,
                    ));
                }
            }
        }
        "thinking_delta" | "thinking" => {
            let delta = val
                .get("delta")
                .or_else(|| val.get("thinking"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Thinking));
            events.push(AcpStreamEvent::ThinkingDelta {
                block_id: val.get("block_id").and_then(|v| v.as_str()).unwrap_or("t0").to_string(),
                text_delta: delta,
                is_complete: val.get("is_complete").and_then(|v| v.as_bool()).unwrap_or(false),
                duration_ms: val.get("duration_ms").and_then(|v| v.as_u64()),
            });
        }
        "message_delta" => {
            let delta = val
                .get("delta")
                .or_else(|| val.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Typing));
            events.push(AcpStreamEvent::MessageDelta {
                message_id: val.get("id").and_then(|v| v.as_str()).unwrap_or("m0").to_string(),
                text_delta: delta,
            });
        }
        // Claude Code full assistant message (with thinking, tool_use, text, usage) OR flat legacy assistant delta
        "assistant" => {
            if let Some(msg) = val.get("message") {
                if let Some(usage) = msg.get("usage") {
                    let input_tokens = usage.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let output_tokens = usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let cache_read = usage
                        .get("cache_read_input_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let cache_creation = usage
                        .get("cache_creation_input_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    if input_tokens + output_tokens + cache_read + cache_creation > 0 {
                        let cw = extract_context_window_from_json(msg);
                        events.push(AcpStreamEvent::TokenUsageUpdated {
                            input_tokens: input_tokens + cache_read + cache_creation,
                            output_tokens,
                            cache_read_tokens: cache_read,
                            context_window_max: cw,
                            is_cumulative_turn_total: false,
                        });
                    }
                }
                if let Some(arr) = msg.get("content").and_then(|c| c.as_array()) {
                    for (idx, block) in arr.iter().enumerate() {
                        match block.get("type").and_then(|v| v.as_str()) {
                            Some("thinking") => {
                                let txt = block
                                    .get("thinking")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::ThinkingDelta {
                                        block_id: format!("t-{idx}"),
                                        text_delta: txt,
                                        is_complete: true,
                                        duration_ms: None,
                                    });
                                }
                            }
                            Some("tool_use") => {
                                let call_id = block
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("c0")
                                    .to_string();
                                let tool_name = block
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Tool")
                                    .to_string();
                                let raw_input = block
                                    .get("input")
                                    .cloned()
                                    .unwrap_or(serde_json::Value::Null);
                                let (title, target_path) =
                                    format_smart_tool_title(&tool_name, &raw_input);
                                if let Some(todos) = extract_todo_items_from_tool(&tool_name, &raw_input) {
                                    events.push(AcpStreamEvent::TodoListUpdated { items: todos });
                                }
                                events.push(AcpStreamEvent::ToolCallStarted {
                                    call_id,
                                    tool_name,
                                    title,
                                    raw_input,
                                    target_path,
                                });
                            }
                            Some("text") => {
                                let txt = block
                                    .get("text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if !txt.is_empty() {
                                    events.push(AcpStreamEvent::MessageDelta {
                                        message_id: msg
                                            .get("id")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("m0")
                                            .to_string(),
                                        text_delta: txt,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
            } else {
                let delta = val
                    .get("delta")
                    .or_else(|| val.get("text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !delta.is_empty() {
                    events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Typing));
                    events.push(AcpStreamEvent::MessageDelta {
                        message_id: val.get("id").and_then(|v| v.as_str()).unwrap_or("m0").to_string(),
                        text_delta: delta,
                    });
                }
            }
        }
        // Claude Code user turn carrying real `tool_result` blocks!
        "user" => {
            if let Some(arr) = val
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_array())
            {
                for block in arr {
                    if block.get("type").and_then(|v| v.as_str()) == Some("tool_result") {
                        let call_id = block
                            .get("tool_use_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("c0")
                            .to_string();
                        let is_error = block
                            .get("is_error")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let full_output = extract_tool_result_text(block.get("content"));
                        let summary = summarize_tool_output(&full_output, is_error);
                        events.push(AcpStreamEvent::ToolCallCompleted {
                            call_id,
                            is_error,
                            summary,
                            diff_hunks: tool_diff_from_output(&full_output),
                            full_output,
                        });
                    }
                }
            }
        }
        // Codex CLI `--json` thread & item events
        "thread.started" => {
            if let Some(tid) = val.get("thread_id").and_then(|v| v.as_str()) {
                events.push(AcpStreamEvent::SessionStarted {
                    session_id: tid.to_string(),
                    model: String::new(),
                    cwd: PathBuf::new(),
                });
            }
        }
        "item.started" | "item.updated" | "item.completed" => {
            if let Some(item) = val.get("item") {
                let itype = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let iid = item.get("id").and_then(|v| v.as_str()).unwrap_or("i0").to_string();
                let done = kind == "item.completed";
                let item_status = item
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let status_failed = matches!(
                    item_status.as_str(),
                    "failed" | "error" | "cancelled" | "canceled" | "declined" | "interrupted" | "rejected"
                );
                match itype {
                    "reasoning" => {
                        let txt = item.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if !txt.is_empty() {
                            events.push(AcpStreamEvent::ThinkingDelta {
                                block_id: iid,
                                text_delta: txt,
                                is_complete: done,
                                duration_ms: None,
                            });
                        }
                    }
                    "file_change" => {
                        let path = item.get("changes").and_then(|v| v.as_array())
                            .and_then(|changes| changes.first())
                            .and_then(|change| change.get("path"))
                            .and_then(|v| v.as_str());
                        let title = path.map(|p| format!("Edit · {p}"))
                            .unwrap_or_else(|| "Edit files".to_string());
                        if !done {
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid,
                                tool_name: "Edit".into(),
                                title,
                                raw_input: item.clone(),
                                target_path: path.map(PathBuf::from),
                            });
                        } else {
                            // A completed item can arrive without a preceding started item.
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid.clone(),
                                tool_name: "Edit".into(),
                                title,
                                raw_input: item.clone(),
                                target_path: path.map(PathBuf::from),
                            });
                            let patch = item.get("diff").and_then(|v| v.as_str()).unwrap_or("");
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id: iid,
                                is_error: status_failed,
                                summary: if status_failed {
                                    format!("Edit failed ({})", if item_status.is_empty() { "error" } else { &item_status })
                                } else {
                                    "Files changed".into()
                                },
                                diff_hunks: tool_diff_from_output(patch),
                                full_output: patch.to_string(),
                            });
                        }
                    }
                    "command_execution" => {
                        let cmd_txt = item
                            .get("command")
                            .and_then(|v| v.as_str())
                            .unwrap_or("shell")
                            .to_string();
                        if !done {
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid,
                                tool_name: "Bash".to_string(),
                                title: format!("Bash · {}", cmd_txt.chars().take(72).collect::<String>()),
                                raw_input: serde_json::json!({ "command": cmd_txt }),
                                target_path: None,
                            });
                        } else {
                            let out = item
                                .get("aggregated_output")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let exit_code = item.get("exit_code").and_then(|v| v.as_i64());
                            let is_error = status_failed
                                || match exit_code {
                                    Some(c) => c != 0,
                                    None => !matches!(item_status.as_str(), "completed" | "succeeded" | "ok"),
                                };
                            let summary = if out.trim().is_empty() && is_error {
                                match exit_code {
                                    Some(c) => format!("Command failed (exit {c})"),
                                    None if !item_status.is_empty() => format!("Command {item_status}"),
                                    None => "Command failed (missing exit code)".to_string(),
                                }
                            } else {
                                summarize_tool_output(&out, is_error)
                            };
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id: iid,
                                is_error,
                                summary,
                                diff_hunks: tool_diff_from_output(&out),
                                full_output: out,
                            });
                        }
                    }
                    "mcp_tool_call" => {
                        let server = item.get("server").and_then(|v| v.as_str()).unwrap_or("mcp");
                        let tool = item.get("tool").and_then(|v| v.as_str()).unwrap_or("call");
                        let raw_input = item
                            .get("arguments")
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        let tool_name = format!("{server}:{tool}");
                        if !done {
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid,
                                tool_name: tool_name.clone(),
                                title: format!("MCP · {tool_name}"),
                                raw_input,
                                target_path: None,
                            });
                        } else {
                            let err_txt = item
                                .get("error")
                                .and_then(|e| {
                                    e.get("message")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .or_else(|| e.as_str().map(str::to_string))
                                        .or_else(|| if e.is_null() { None } else { Some(e.to_string()) })
                                });
                            let is_error = status_failed || err_txt.is_some();
                            let full_output = err_txt
                                .unwrap_or_else(|| extract_tool_result_text(item.get("result")));
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id: iid,
                                is_error,
                                summary: summarize_tool_output(&full_output, is_error),
                                diff_hunks: None,
                                full_output,
                            });
                        }
                    }
                    "web_search" => {
                        let query = item
                            .get("query")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if !done {
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid,
                                tool_name: "WebSearch".to_string(),
                                title: format!("WebSearch · {}", query.chars().take(72).collect::<String>()),
                                raw_input: serde_json::json!({ "query": query }),
                                target_path: None,
                            });
                        } else {
                            let full_output = extract_tool_result_text(item.get("result"));
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id: iid,
                                is_error: status_failed,
                                summary: if full_output.is_empty() {
                                    format!("Searched: {}", query.chars().take(60).collect::<String>())
                                } else {
                                    summarize_tool_output(&full_output, status_failed)
                                },
                                diff_hunks: None,
                                full_output,
                            });
                        }
                    }
                    "todo_list" => {
                        if let Some(arr) = item.get("items").and_then(|v| v.as_array()) {
                            let items: Vec<AgentTodoItem> = arr
                                .iter()
                                .enumerate()
                                .filter_map(|(idx, it)| {
                                    let content = it
                                        .get("text")
                                        .or_else(|| it.get("content"))
                                        .and_then(|v| v.as_str())?
                                        .trim()
                                        .to_string();
                                    if content.is_empty() {
                                        return None;
                                    }
                                    let status = if let Some(done_flag) = it.get("completed").and_then(|v| v.as_bool()) {
                                        if done_flag { "completed" } else { "pending" }.to_string()
                                    } else {
                                        it.get("status")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("pending")
                                            .to_string()
                                    };
                                    let id = it
                                        .get("id")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .unwrap_or_else(|| format!("codex-todo-{}", idx + 1));
                                    Some(AgentTodoItem { id, content, status })
                                })
                                .collect();
                            if !items.is_empty() {
                                events.push(AcpStreamEvent::TodoListUpdated { items });
                            }
                        }
                    }
                    "function_call" | "custom_tool_call" | "tool_call" | "collab_tool_call" => {
                        let tool_name = item
                            .get("name")
                            .or_else(|| item.get("tool"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(itype)
                            .to_string();
                        let raw_input = item
                            .get("arguments")
                            .or_else(|| item.get("input"))
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        if !done {
                            let (title, target_path) = format_smart_tool_title(&tool_name, &raw_input);
                            events.push(AcpStreamEvent::ToolCallStarted {
                                call_id: iid,
                                tool_name,
                                title,
                                raw_input,
                                target_path,
                            });
                        } else {
                            let err_txt = item
                                .get("error")
                                .and_then(|e| {
                                    e.get("message")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .or_else(|| e.as_str().map(str::to_string))
                                        .or_else(|| if e.is_null() { None } else { Some(e.to_string()) })
                                });
                            let is_error = status_failed || err_txt.is_some();
                            let full_output = err_txt.unwrap_or_else(|| {
                                extract_tool_result_text(item.get("output").or_else(|| item.get("result")))
                            });
                            events.push(AcpStreamEvent::ToolCallCompleted {
                                call_id: iid,
                                is_error,
                                summary: summarize_tool_output(&full_output, is_error),
                                diff_hunks: None,
                                full_output,
                            });
                        }
                    }
                    "error" => {
                        let msg = item
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Codex item error")
                            .to_string();
                        if status_failed || !codex_advisory(&msg) {
                            events.push(AcpStreamEvent::Error {
                                code: "codex_item_error".into(),
                                message: msg,
                            });
                        }
                    }
                    "agent_message" if done => {
                        let txt = item.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if !txt.is_empty() {
                            events.push(AcpStreamEvent::MessageDelta {
                                message_id: iid,
                                text_delta: txt,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        "turn.failed" => {
            let msg = val
                .pointer("/error/message")
                .or_else(|| val.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("Codex turn failed")
                .to_string();
            events.push(AcpStreamEvent::Error {
                code: "codex_turn_failed".into(),
                message: msg,
            });
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::ErrorWarning));
            events.push(AcpStreamEvent::TurnCompleted {
                stop_reason: "error".into(),
                total_duration_ms: 0,
            });
        }
        "tool_use" | "tool_call_started" | "tool_execution_start" => {
            let call_id = val
                .get("id")
                .or_else(|| val.get("toolCallId"))
                .or_else(|| val.get("part").and_then(|p| p.get("callID").or_else(|| p.get("id"))))
                .and_then(|v| v.as_str())
                .unwrap_or("c0")
                .to_string();
            let tool_name = val
                .get("name")
                .or_else(|| val.get("toolName"))
                .or_else(|| val.get("part").and_then(|p| p.get("tool")))
                .and_then(|v| v.as_str())
                .unwrap_or("Tool")
                .to_string();
            let raw_input = val
                .get("input")
                .or_else(|| val.get("args"))
                .or_else(|| val.get("part").and_then(|p| p.get("state")).and_then(|s| s.get("input")))
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let (mut title, target_path) = format_smart_tool_title(&tool_name, &raw_input);
            if let Some(oc_title) = val
                .get("part")
                .and_then(|p| p.get("state"))
                .and_then(|s| s.get("title"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                title = format!("{tool_name} · {oc_title}");
            }
            if let Some(todos) = extract_todo_items_from_tool(&tool_name, &raw_input) {
                events.push(AcpStreamEvent::TodoListUpdated { items: todos });
            }
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::ExecutingTool));
            events.push(AcpStreamEvent::ToolCallStarted {
                call_id: call_id.clone(),
                title,
                tool_name,
                raw_input,
                target_path,
            });
            // OpenCode emits completed/error state inside the same `tool_use` part payload!
            if let Some(st) = val.get("part").and_then(|p| p.get("state")) {
                let status = st.get("status").and_then(|v| v.as_str()).unwrap_or("");
                if status == "completed" || status == "error" {
                    let full_output = extract_tool_result_text(st.get("output").or_else(|| st.get("error")));
                    let is_err = status == "error";
                    events.push(AcpStreamEvent::ToolCallCompleted {
                        call_id,
                        is_error: is_err,
                        summary: summarize_tool_output(&full_output, is_err),
                        diff_hunks: tool_diff_from_output(&full_output),
                        full_output,
                    });
                }
            }
        }
        "tool_execution_end" => {
            let call_id = val
                .get("toolCallId")
                .or_else(|| val.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("c0")
                .to_string();
            let full_output = extract_tool_result_text(val.get("result").or_else(|| val.get("output")));
            let is_error = val.get("isError").or_else(|| val.get("is_error")).and_then(|v| v.as_bool()).unwrap_or(false);
            events.push(AcpStreamEvent::ToolCallCompleted {
                call_id,
                is_error,
                summary: summarize_tool_output(&full_output, is_error),
                diff_hunks: tool_diff_from_output(&full_output),
                full_output,
            });
        }
        // OpenCode `--format json` and Gemini `--output-format stream-json` text/reasoning parts
        "text" | "message" => {
            let role = val.get("role").and_then(|v| v.as_str()).unwrap_or("assistant");
            if role != "user" {
                let txt = val
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .or_else(|| val.get("content"))
                    .or_else(|| val.get("text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !txt.is_empty() {
                    events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Typing));
                    events.push(AcpStreamEvent::MessageDelta {
                        message_id: val
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("m-ext")
                            .to_string(),
                        text_delta: txt,
                    });
                }
            }
        }
        "reasoning" => {
            let txt = val
                .get("part")
                .and_then(|p| p.get("text"))
                .or_else(|| val.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if !txt.is_empty() {
                events.push(AcpStreamEvent::ThinkingDelta {
                    block_id: "t-reason".into(),
                    text_delta: txt,
                    is_complete: false,
                    duration_ms: None,
                });
            }
        }
        "tool_result" | "tool_call_completed" => {
            let full_output = extract_tool_result_text(val.get("content").or_else(|| val.get("output")));
            let is_error = val.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
            let summary = val
                .get("summary")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| summarize_tool_output(&full_output, is_error));
            events.push(AcpStreamEvent::ToolCallCompleted {
                call_id: val.get("tool_use_id").or_else(|| val.get("id")).and_then(|v| v.as_str()).unwrap_or("c0").to_string(),
                is_error,
                summary,
                diff_hunks: tool_diff_from_output(&full_output),
                full_output,
            });
        }
        "permission_request" => {
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::WaitingApproval));
            events.push(AcpStreamEvent::PermissionRequested {
                request_id: val.get("request_id").and_then(|v| v.as_str()).unwrap_or("perm-1").to_string(),
                tool_name: val.get("tool_name").and_then(|v| v.as_str()).unwrap_or("Bash").to_string(),
                command_or_path: val.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                reason: val.get("reason").and_then(|v| v.as_str()).unwrap_or("Needs approval").to_string(),
            });
        }
        "todo_update" => {
            if let Some(arr) = val.get("items").and_then(|v| v.as_array()) {
                let items: Vec<AgentTodoItem> = arr
                    .iter()
                    .filter_map(|it| serde_json::from_value(it.clone()).ok())
                    .collect();
                events.push(AcpStreamEvent::TodoListUpdated { items });
            }
        }
        "usage" | "token_usage" => {
            events.push(AcpStreamEvent::TokenUsageUpdated {
                input_tokens: val.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                output_tokens: val.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                cache_read_tokens: val.get("cache_read_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                context_window_max: extract_context_window_from_json(&val),
                is_cumulative_turn_total: false,
            });
        }
        "compact_complete" => {
            events.push(AcpStreamEvent::CompactionCompleted {
                before_tokens: val.get("before_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                after_tokens: val.get("after_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
                summary: val.get("summary").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            });
        }
        // OMP / Pi (`omp --mode json -p`) structured NDJSON events
        "session" => {
            if let Some(sid) = val.get("id").and_then(|v| v.as_str()) {
                if !sid.is_empty() {
                    events.push(AcpStreamEvent::SessionStarted {
                        session_id: sid.to_string(),
                        model: String::new(),
                        cwd: val
                            .get("cwd")
                            .and_then(|v| v.as_str())
                            .map(PathBuf::from)
                            .unwrap_or_default(),
                    });
                }
            }
        }
        "message_update" => {
            if let Some(ev) = val.get("assistantMessageEvent") {
                match ev.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                    "text_delta" => {
                        let txt = ev.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                        if !txt.is_empty() {
                            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Typing));
                            events.push(AcpStreamEvent::MessageDelta {
                                message_id: format!(
                                    "omp-m-{}",
                                    ev.get("contentIndex").and_then(|v| v.as_u64()).unwrap_or(0)
                                ),
                                text_delta: txt.to_string(),
                            });
                        }
                    }
                    "thinking_delta" => {
                        let txt = ev.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                        if !txt.is_empty() {
                            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Thinking));
                            events.push(AcpStreamEvent::ThinkingDelta {
                                block_id: format!(
                                    "omp-t-{}",
                                    ev.get("contentIndex").and_then(|v| v.as_u64()).unwrap_or(0)
                                ),
                                text_delta: txt.to_string(),
                                is_complete: false,
                                duration_ms: None,
                            });
                        }
                    }
                    "thinking_end" => {
                        events.push(AcpStreamEvent::ThinkingDelta {
                            block_id: format!(
                                "omp-t-{}",
                                ev.get("contentIndex").and_then(|v| v.as_u64()).unwrap_or(0)
                            ),
                            text_delta: String::new(),
                            is_complete: true,
                            duration_ms: None,
                        });
                    }
                    "error" => {
                        let err_msg = ev
                            .get("error")
                            .and_then(|e| e.get("errorMessage").or_else(|| e.get("message")))
                            .or_else(|| ev.get("reason"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("OMP model error")
                            .to_string();
                        events.push(AcpStreamEvent::Error {
                            code: "omp_error".into(),
                            message: err_msg,
                        });
                        events.push(AcpStreamEvent::TurnCompleted {
                            stop_reason: "error".into(),
                            total_duration_ms: 0,
                        });
                    }
                    _ => {}
                }
            }
        }
        "message_end" => {
            if let Some(msg) = val.get("message") {
                if msg.get("role").and_then(|v| v.as_str()) == Some("assistant") {
                    if let Some(usage) = msg.get("usage") {
                        let inp = usage
                            .get("input")
                            .or_else(|| usage.get("input_tokens"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let outp = usage
                            .get("output")
                            .or_else(|| usage.get("output_tokens"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let cached = usage
                            .get("cacheRead")
                            .or_else(|| usage.get("cache_read_tokens"))
                            .or_else(|| usage.get("cache_read_input_tokens"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let cache_write = usage
                            .get("cacheWrite")
                            .or_else(|| usage.get("cache_creation_input_tokens"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        if inp + outp + cached + cache_write > 0 {
                            let cw = extract_context_window_from_json(msg);
                            let effective_inp = if cached > 0 && cache_write == 0 && inp >= cached {
                                inp
                            } else {
                                inp + cached + cache_write
                            };
                            events.push(AcpStreamEvent::TokenUsageUpdated {
                                input_tokens: effective_inp,
                                output_tokens: outp,
                                cache_read_tokens: cached,
                                context_window_max: cw,
                                is_cumulative_turn_total: false,
                            });
                        }
                    }
                    if msg.get("stopReason").and_then(|v| v.as_str()) == Some("error") {
                        if let Some(em) = msg.get("errorMessage").and_then(|v| v.as_str()) {
                            if !em.trim().is_empty() {
                                events.push(AcpStreamEvent::Error {
                                    code: "omp_error".into(),
                                    message: em.to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
        "agent_end" | "session_settled" => {
            events.push(AcpStreamEvent::ActivityStateChanged(AgentActivityState::Celebrating));
            events.push(AcpStreamEvent::TurnCompleted {
                stop_reason: "end_turn".into(),
                total_duration_ms: 0,
            });
        }
        "prompt_result" => {
            let status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(status, "completed" | "error" | "aborted" | "failed") {
                if status != "completed" {
                    if let Some(em) = val
                        .get("error")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                    {
                        events.push(AcpStreamEvent::Error {
                            code: "omp_prompt_result_error".into(),
                            message: em.to_string(),
                        });
                    }
                }
                events.push(AcpStreamEvent::TurnCompleted {
                    stop_reason: if status == "completed" { "end_turn" } else { "error" }.into(),
                    total_duration_ms: 0,
                });
            }
        }
        "response" => {
            let cmd_name = val.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let ok = val.get("success").and_then(|v| v.as_bool()).unwrap_or(true);
            if !ok && cmd_name == "get_session_stats" {
                // Older OMP/Pi builds may not implement this read-only query.
            } else if !ok {
                let err_msg = val
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("RPC command failed")
                    .to_string();
                events.push(AcpStreamEvent::Error {
                    code: format!("rpc_{cmd_name}_error"),
                    message: err_msg,
                });
                if matches!(cmd_name, "prompt" | "follow_up" | "steer") {
                    events.push(AcpStreamEvent::TurnCompleted {
                        stop_reason: "error".into(),
                        total_duration_ms: 0,
                    });
                }
            } else if cmd_name == "get_session_stats" {
                if let Some(usage) = val.pointer("/data/contextUsage") {
                    let tokens = usage.get("tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let window = usage.get("contextWindow").and_then(|v| v.as_u64()).unwrap_or(0);
                    if tokens > 0 || window > 0 {
                        events.push(AcpStreamEvent::TokenUsageUpdated {
                            input_tokens: tokens,
                            output_tokens: 0,
                            cache_read_tokens: 0,
                            context_window_max: window,
                            is_cumulative_turn_total: false,
                        });
                    }
                }
            } else if cmd_name == "get_state" {
                let window = val.pointer("/data/model/contextWindow")
                    .and_then(|v| v.as_u64()).unwrap_or(0);
                if window > 0 {
                    events.push(AcpStreamEvent::TokenUsageUpdated {
                        input_tokens: 0, output_tokens: 0, cache_read_tokens: 0,
                        context_window_max: window, is_cumulative_turn_total: false,
                    });
                }
                if let Some(sid) = val
                    .get("data")
                    .and_then(|d| d.get("sessionId").or_else(|| d.get("session_id")))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let model = val
                        .pointer("/data/model/id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    events.push(AcpStreamEvent::SessionStarted {
                        session_id: sid.to_string(),
                        model,
                        cwd: PathBuf::new(),
                    });
                }
            }
        }
        // OpenCode `step_finish` token usage & errors
        "step_finish" => {
            if let Some(tokens) = val.get("part").and_then(|p| p.get("tokens")) {
                let inp = tokens.get("input").and_then(|v| v.as_u64()).unwrap_or(0);
                let outp = tokens.get("output").and_then(|v| v.as_u64()).unwrap_or(0);
                let cached = tokens
                    .get("cache")
                    .and_then(|c| c.get("read"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let cache_write = tokens
                    .get("cache")
                    .and_then(|c| c.get("write"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if inp + outp + cached + cache_write > 0 {
                    let cw = extract_context_window_from_json(&val);
                    let effective_inp = if cached > 0 && cache_write == 0 && inp >= cached {
                        inp
                    } else {
                        inp + cached + cache_write
                    };
                    events.push(AcpStreamEvent::TokenUsageUpdated {
                        input_tokens: effective_inp,
                        output_tokens: outp,
                        cache_read_tokens: cached,
                        context_window_max: cw,
                        is_cumulative_turn_total: false,
                    });
                }
            }
        }
        "error" => {
            let msg = val
                .get("error")
                .and_then(|e| {
                    e.get("data")
                        .and_then(|d| d.get("message"))
                        .or_else(|| e.get("message"))
                        .or_else(|| e.as_str().map(|_| e))
                })
                .and_then(|v| v.as_str())
                .or_else(|| val.get("message").and_then(|v| v.as_str()))
                .unwrap_or("Agent returned an error")
                .to_string();
            events.push(AcpStreamEvent::Error {
                code: "cli_error".into(),
                message: msg,
            });
        }
        "result" | "turn_completed" | "turn.completed" => {
            if let Some(usage) = val.get("usage") {
                let input_tokens = usage.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let output_tokens = usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let is_openai_cached = usage.get("cached_input_tokens").is_some();
                let cache_read = usage
                    .get("cache_read_input_tokens")
                    .or_else(|| usage.get("cached_input_tokens"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let cache_creation = usage
                    .get("cache_creation_input_tokens")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if input_tokens + output_tokens + cache_read + cache_creation > 0 {
                    let cw = extract_context_window_from_json(&val);
                    // OpenAI/Codex `input_tokens` ALREADY includes `cached_input_tokens`;
                    // Anthropic `input_tokens` is uncached delta only (`input + cache_read + cache_creation`).
                    let effective_inp = if is_openai_cached {
                        input_tokens
                    } else {
                        input_tokens + cache_read + cache_creation
                    };
                    events.push(AcpStreamEvent::TokenUsageUpdated {
                        input_tokens: effective_inp,
                        output_tokens,
                        cache_read_tokens: cache_read,
                        context_window_max: cw,
                        is_cumulative_turn_total: true,
                    });
                }
            }
            if let Some(sid) = val.get("session_id").and_then(|v| v.as_str()) {
                events.push(AcpStreamEvent::SessionStarted {
                    session_id: sid.to_string(),
                    model: String::new(),
                    cwd: PathBuf::new(),
                });
            }
            let stop_reason = val
                .get("stop_reason")
                .or_else(|| val.get("subtype"))
                .and_then(|v| v.as_str())
                .unwrap_or("end_turn")
                .to_string();
            let is_err_result = val.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false)
                || turn_stop_failed(&stop_reason);
            if is_err_result {
                if let Some(message) = val.pointer("/error/message").or_else(|| val.get("result"))
                    .and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
                {
                    events.push(AcpStreamEvent::Error { code: "agent_result".into(), message: message.into() });
                }
            }
            events.push(AcpStreamEvent::ActivityStateChanged(if is_err_result {
                AgentActivityState::ErrorWarning
            } else {
                AgentActivityState::Celebrating
            }));
            events.push(AcpStreamEvent::TurnCompleted {
                stop_reason: if is_err_result && !turn_stop_failed(&stop_reason) {
                    "error".into()
                } else {
                    stop_reason
                },
                total_duration_ms: val.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0),
            });
        }
        _ => {}
    }
    events
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionQuotaStatus {
    pub provider_name: String,
    pub five_hour_used_pct: f32,
    pub weekly_used_pct: f32,
    pub reset_countdown_secs: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_all_eight_builtin_cli_connectors() {
        let probed = probe_all_connectors();
        assert!(probed.len() >= 9);
    }

    #[test]
    fn parses_full_acp_stream_events_thinking_tools_todo_usage_and_compact() {
        let lines = [
            r#"{"type":"thinking_delta","block_id":"t1","delta":"analyzing crate..."}"#,
            r#"{"type":"tool_use","id":"c1","name":"Read","input":{"file_path":"src/main.rs"}}"#,
            r#"{"type":"tool_result","tool_use_id":"c1","summary":"Read 40 lines","content":"fn main(){}"}"#,
            r#"{"type":"todo_update","items":[{"id":"1","content":"Build ACP","status":"completed"}]}"#,
            r#"{"type":"usage","input_tokens":4800,"output_tokens":1100,"context_window_max":1000000}"#,
            r#"{"type":"compact_complete","before_tokens":48000,"after_tokens":2400,"summary":"Compacted"}"#,
        ];
        let mut all = Vec::new();
        for l in lines {
            all.extend(parse_acp_jsonl_line(l));
        }
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { .. })));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallStarted { tool_name, .. } if tool_name == "Read")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallCompleted { .. })));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TodoListUpdated { items } if items.len() == 1)));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { input_tokens: 4800, context_window_max: 1000000, .. })));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::CompactionCompleted { after_tokens: 2400, .. })));
    }

    #[test]
    fn retains_real_edit_patch_and_codex_file_change_card() {
        let patch = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new\n";
        let event = serde_json::json!({"type":"tool_result","tool_use_id":"edit-1","content":patch});
        let events = parse_acp_jsonl_line(&event.to_string());
        assert!(events.iter().any(|e| matches!(e,
            AcpStreamEvent::ToolCallCompleted { diff_hunks: Some(hunks), .. }
            if hunks.len() == 1 && hunks[0].file == PathBuf::from("src/a.rs")
                && hunks[0].added == 1 && hunks[0].removed == 1)));
        let file_change = r#"{"type":"item.completed","item":{"id":"edit-2","type":"file_change","changes":[{"path":"src/a.rs","kind":"update"}]}}"#;
        let events = parse_acp_jsonl_line(file_change);
        assert!(events.iter().any(|e| matches!(e,
            AcpStreamEvent::ToolCallStarted { title, target_path: Some(path), .. }
            if title.contains("src/a.rs") && path == &PathBuf::from("src/a.rs"))));
        assert!(events.iter().any(|e| matches!(e,
            AcpStreamEvent::ToolCallCompleted { diff_hunks: None, .. })));
    }

    #[test]
    fn parses_real_claude_stream_json_and_codex_json_events() {
        let lines = [
            r#"{"type":"system","session_id":"sess-42","model":"claude-sonnet-4-6","cwd":"D:\\Nakroth\\App"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Checking rail spacing..."}}}"#,
            r#"{"type":"assistant","message":{"id":"msg1","usage":{"input_tokens":1200,"output_tokens":340,"cache_read_input_tokens":500},"content":[{"type":"tool_use","id":"tu1","name":"Bash","input":{"command":"cargo check --workspace"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"tu1","content":"Finished dev profile","is_error":false}]}}"#,
            r#"{"type":"item.completed","item":{"id":"i1","type":"reasoning","text":"Codex reasoning step"}}"#,
        ];
        let mut all = Vec::new();
        for l in lines {
            all.extend(parse_acp_jsonl_line(l));
        }
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::SessionStarted { session_id, .. } if session_id == "sess-42")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { text_delta, .. } if text_delta.contains("rail spacing"))));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallStarted { title, .. } if title.contains("cargo check"))));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallCompleted { call_id, is_error: false, .. } if call_id == "tu1")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { text_delta, .. } if text_delta.contains("Codex reasoning"))));
    }

    #[test]
    fn parses_agy_and_omp_json_events_without_meta_step_noise() {
        let agy_lines = [
            r#"{"event":"init","conversation_id":"conv-1","init":{"model":"gemini-4-neon-low","cwd":"D:\\Nakroth"}}"#,
            r#"{"event":"step_update","step_update":{"step_index":0,"state":"DONE","step_type":"user_input"}}"#,
            r#"{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"system_message"}}"#,
            r#"{"event":"step_update","step_update":{"step_index":2,"state":"DONE","step_type":"planner_response","text_delta":"Halo!"}}"#,
            r#"{"event":"result","result":{"conversation_id":"conv-1","status":"SUCCESS","duration_seconds":1.2}}"#,
        ];
        let mut agy_evs = Vec::new();
        for l in agy_lines {
            agy_evs.extend(parse_acp_jsonl_line(l));
        }
        assert!(!agy_evs.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallStarted { .. })), "user_input/system_message must never become tool calls");
        assert!(agy_evs.iter().any(|e| matches!(e, AcpStreamEvent::MessageDelta { text_delta, .. } if text_delta == "Halo!")));

        let omp_lines = [
            r#"{"type":"session","version":3,"id":"omp-sess-1","cwd":"D:\\Nakroth"}"#,
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":0,"delta":"thinking..."}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1,"delta":"OK!"}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","usage":{"input":100,"output":20,"cacheRead":50}}}"#,
            r#"{"type":"agent_end"}"#,
        ];
        let mut omp_evs = Vec::new();
        for l in omp_lines {
            omp_evs.extend(parse_acp_jsonl_line(l));
        }
        assert!(omp_evs.iter().any(|e| matches!(e, AcpStreamEvent::SessionStarted { session_id, .. } if session_id == "omp-sess-1")));
        assert!(omp_evs.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { text_delta, .. } if text_delta == "thinking...")));
        assert!(omp_evs.iter().any(|e| matches!(e, AcpStreamEvent::MessageDelta { text_delta, .. } if text_delta == "OK!")));
        assert!(omp_evs.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { output_tokens: 20, .. })));
        assert!(omp_evs.iter().any(|e| matches!(e, AcpStreamEvent::TurnCompleted { .. })));
    }

    #[test]
    fn omp_rpc_stats_report_actual_context_usage() {
        let state = parse_acp_jsonl_line(r#"{"type":"response","command":"get_state","success":true,"data":{"sessionId":"s1","model":{"id":"custom","contextWindow":200000}}}"#);
        assert!(state.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { context_window_max: 200000, .. })));
        let stats = parse_acp_jsonl_line(r#"{"type":"response","command":"get_session_stats","success":true,"data":{"contextUsage":{"tokens":51000,"contextWindow":200000}}}"#);
        assert!(stats.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { input_tokens: 51000, context_window_max: 200000, is_cumulative_turn_total: false, .. })));
    }

    #[test]
    fn parses_real_antigravity_agy_stream_json_events() {
        let lines = [
            r#"{"event":"init","conversation_id":"conv-agy-1","init":{"cwd":"D:\\Nakroth","tools":["view_file"]}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"conv-agy-1","step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"Hello "}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"conv-agy-1","step_index":3,"state":"DONE","step_type":"agent_response","text_delta":"world","duration_seconds":3.5,"usage":{"input_tokens":1200,"output_tokens":42,"cache_read_tokens":900}}}"#,
            r#"{"event":"result","result":{"conversation_id":"conv-agy-1","status":"SUCCESS","response":"Hello world","duration_seconds":4.2,"num_turns":1,"usage":{"input_tokens":1200,"output_tokens":42,"cache_read_tokens":900}}}"#,
        ];
        let mut all = Vec::new();
        for l in lines {
            all.extend(parse_acp_jsonl_line(l));
        }
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::SessionStarted { session_id, .. } if session_id == "conv-agy-1")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::MessageDelta { text_delta, .. } if text_delta == "Hello ")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { cache_read_tokens: 900, context_window_max: 0, .. })));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TurnCompleted { total_duration_ms: 4200, .. })));
    }

    #[test]
    fn parses_agy_acp_jsonrpc_2_0_and_codex_app_server_events() {
        let lines = [
            r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"agy-acp-99","models":{"currentModelId":"gemini-4-neon-low"}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"agy-acp-99","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"Thinking about Rust..."}}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"agy-acp-99","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Ready!"}}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"agy-acp-99","update":{"sessionUpdate":"tool_call","toolCallId":"tc-1","title":"Read Cargo.toml","kind":"read","status":"in_progress"}}}"#,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"agy-acp-99","update":{"sessionUpdate":"tool_call_update","toolCallId":"tc-1","status":"completed","rawOutput":"[package]"}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn","usage":{"inputTokens":2400,"outputTokens":180,"cachedReadTokens":1200}}}"#,
            r#"{"jsonrpc":"2.0","method":"item/reasoning/summaryTextDelta","params":{"itemId":"r1","delta":"Codex step"}}"#,
            r#"{"jsonrpc":"2.0","method":"item/agentMessage/delta","params":{"itemId":"m1","delta":"Done"}}"#,
        ];
        let mut all = Vec::new();
        for l in lines {
            all.extend(parse_acp_jsonl_line(l));
        }
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::SessionStarted { session_id, .. } if session_id == "agy-acp-99")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { text_delta, .. } if text_delta.contains("Thinking about Rust"))));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::MessageDelta { text_delta, .. } if text_delta == "Ready!")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallStarted { call_id, title, .. } if call_id == "tc-1" && title == "Read Cargo.toml")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallCompleted { call_id, is_error: false, .. } if call_id == "tc-1")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { output_tokens: 180, cache_read_tokens: 1200, .. })));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TurnCompleted { stop_reason, .. } if stop_reason == "end_turn")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ThinkingDelta { text_delta, .. } if text_delta == "Codex step")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::MessageDelta { text_delta, .. } if text_delta == "Done")));

        // Codex `turn.failed` must always emit a visible Error (never silent blank reply)
        let failed = parse_acp_jsonl_line(
            r#"{"type":"turn.failed","error":{"message":"The model `gpt-x` does not exist"}}"#,
        );
        assert!(failed.iter().any(|e| matches!(e, AcpStreamEvent::Error { message, .. } if message.contains("does not exist"))));
    }

    #[test]
    fn context_capacity_uses_active_model_and_live_protocol_values() {
        let multi = serde_json::json!({"model":"claude-z", "modelUsage": {
            "claude-a": {"contextWindow": 200000}, "claude-z": {"contextWindow": 1000000}
        }});
        assert_eq!(extract_context_window_from_json(&multi), 1000000);
        let unknown = serde_json::json!({"modelUsage": {
            "claude-a": {"contextWindow": 200000}, "claude-z": {"contextWindow": 1000000}
        }});
        assert_eq!(extract_context_window_from_json(&unknown), 0);
        let codex = parse_acp_jsonl_line(r#"{"jsonrpc":"2.0","method":"thread/tokenUsage/updated","params":{"tokenUsage":{"last":{"totalTokens":51000},"modelContextWindow":1000000}}}"#);
        assert!(codex.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated {
            input_tokens: 51000, context_window_max: 1000000, is_cumulative_turn_total: false, ..
        })));
        let acp = parse_acp_jsonl_line(r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"usage_update","used":51000}}}"#);
        assert!(!acp.iter().any(|e| matches!(e, AcpStreamEvent::TokenUsageUpdated { context_window_max: 1000000, .. })));
    }

    #[test]
    fn parses_claude_model_usage_real_context_window_and_infers_model_capacities() {
        assert_eq!(infer_context_window_for_model("claude-opus-4-6[1m]"), 1_000_000);
        assert_eq!(infer_context_window_for_model("claude-opus-4-6"), 200_000);
        assert_eq!(infer_context_window_for_model("claude-sonnet-4-6"), 200_000);
        assert_eq!(infer_context_window_for_model("claude-haiku-5-5"), 1_000_000);
        assert_eq!(infer_context_window_for_model("claude-sonnet-5"), 1_000_000);
        assert_eq!(infer_context_window_for_model("gemini-2.5-pro"), 0);
        assert_eq!(infer_context_window_for_model("gpt-5.4-codex"), 0);
        assert_eq!(infer_context_window_for_model("claude-sonnet-4-5"), 0);
        assert_eq!(infer_context_window_for_model("deepseek-chat"), 0);

        let result_line = r#"{"type":"result","subtype":"success","usage":{"input_tokens":12000,"output_tokens":800,"cache_read_input_tokens":4000},"modelUsage":{"claude-opus-4-6[1m]":{"inputTokens":12000,"outputTokens":800,"contextWindow":1000000}}}"#;
        let evs = parse_acp_jsonl_line(result_line);
        assert!(evs.iter().any(|e| matches!(
            e,
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens: 16_000,
                output_tokens: 800,
                cache_read_tokens: 4_000,
                context_window_max: 1_000_000,
                is_cumulative_turn_total: true,
            }
        )));

        // Codex `cached_input_tokens` is a subset of `input_tokens` — MUST NOT be double-counted!
        let codex_turn = r#"{"type":"turn.completed","usage":{"input_tokens":45000,"cached_input_tokens":38000,"output_tokens":900}}"#;
        let cevs = parse_acp_jsonl_line(codex_turn);
        assert!(cevs.iter().any(|e| matches!(
            e,
            AcpStreamEvent::TokenUsageUpdated {
                input_tokens: 45_000,
                output_tokens: 900,
                cache_read_tokens: 38_000,
                is_cumulative_turn_total: true,
                ..
            }
        )));
    }

    #[test]
    fn nk22_ignore_only_known_advisories_in_item_errors() {
        for (message, fatal) in [
            ("'features.rmcp_client' is ignored. This feature is enabled by default.", false),
            ("Codex is ignoring 1 unrecognized configuration setting. Check for typos or deprecated settings.\nuser (C:/fixture/config.toml): 'features.rmcp_client' is ignored.", false),
            ("user (C:/fixture/config.toml): 'features.rmcp_client' is ignored.\ninvalid transport", true),
            ("running async SessionEnd hook synchronously in C:/fixture/hooks.json", false),
            ("running async SessionEnd hook synchronously", false),
            ("SessionEnd hook failed: exit code 1", true),
            ("failed to parse features.rmcp_client", true),
            ("invalid transport", true),
        ] {
            let line = serde_json::json!({"type":"item.completed", "item":{"type":"error", "message":message}});
            for _ in 0..2 {
                let events = parse_acp_jsonl_line(&line.to_string());
                assert_eq!(events.iter().any(|e| matches!(e, AcpStreamEvent::Error { .. })), fatal, "{message}");
            }
        }
    }

    #[test]
    fn nk04_terminal_errors_keep_details() {
        for line in [
            r#"{"jsonrpc":"2.0","method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"invalid transport"}}}}"#,
            r#"{"type":"result","is_error":true,"subtype":"success","result":"invalid transport"}"#,
        ] {
            let events = parse_acp_jsonl_line(line);
            assert!(events.iter().any(|e| matches!(e, AcpStreamEvent::Error { message, .. } if message == "invalid transport")));
            assert!(events.iter().any(|e| matches!(e, AcpStreamEvent::TurnCompleted { stop_reason, .. } if turn_stop_failed(stop_reason))));
            assert!(!events.iter().any(|e| matches!(e, AcpStreamEvent::ActivityStateChanged(AgentActivityState::Celebrating))));
        }
    }

    #[test]
    fn parses_codex_mcp_failed_command_and_turn_failed() {
        let lines = [
            r#"{"type":"item.started","item":{"id":"m1","type":"mcp_tool_call","server":"fs","tool":"read","arguments":{"path":"a.cpp"},"status":"in_progress"}}"#,
            r#"{"type":"item.completed","item":{"id":"m1","type":"mcp_tool_call","server":"fs","tool":"read","status":"failed","error":{"message":"permission denied"}}}"#,
            r#"{"type":"item.completed","item":{"id":"c1","type":"command_execution","command":"g++ a.cpp","aggregated_output":"","status":"failed"}}"#,
            r#"{"type":"turn.failed","error":{"message":"Tool execution failed on gpt-6.3-astra"}}"#,
        ];
        let mut all = Vec::new();
        for l in lines {
            all.extend(parse_acp_jsonl_line(l));
        }
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallStarted { call_id, tool_name, .. } if call_id == "m1" && tool_name == "fs:read")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallCompleted { call_id, is_error: true, full_output, .. } if call_id == "m1" && full_output.contains("permission denied"))));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::ToolCallCompleted { call_id, is_error: true, .. } if call_id == "c1")));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::Error { code, message } if code == "codex_turn_failed" && message.contains("gpt-6.3-astra"))));
        assert!(all.iter().any(|e| matches!(e, AcpStreamEvent::TurnCompleted { stop_reason, .. } if stop_reason == "error")));
    }
}
