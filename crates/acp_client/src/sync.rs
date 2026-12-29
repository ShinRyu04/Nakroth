use crate::{probe_cli_readiness, AgentPermissionPolicy, AgentProviderKind, ReadinessStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedModelOption {
    /// Raw model identifier passed to CLI / API (empty string = CLI default).
    pub id: String,
    /// Human-readable display label shown in the Composer Model Picker.
    pub label: String,
    /// Optional subtle subtitle (e.g. "via magpie", "opus", "codex").
    pub description: Option<String>,
    pub provider: AgentProviderKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncedProviderEntry {
    pub kind: AgentProviderKind,
    pub display_name: String,
    pub badge: String,
    pub icon_asset: String,
    pub installed: bool,
    pub binary_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncedPastSession {
    pub session_id: String,
    pub provider: AgentProviderKind,
    pub title: String,
    pub cwd: PathBuf,
    pub source_path: PathBuf,
    pub updated_at_epoch_secs: u64,
    pub relative_age: String,
    pub approx_tokens: u64,
    pub message_count: usize,
    pub is_current_project: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SyncedReplayTurn {
    User(String),
    Assistant(String),
    Tool { name: String, summary: String },
}

#[derive(Debug, Clone)]
pub struct SyncedDefaults {
    pub model_label: String,
    pub model_id: String,
    pub policy: AgentPermissionPolicy,
    pub effort: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionOption {
    pub policy: AgentPermissionPolicy,
    pub label: String,
    pub cli_value: String,
}

#[derive(Debug, Clone)]
pub struct ProviderCapabilities {
    pub permission_label: String,
    pub permissions: Vec<PermissionOption>,
    pub effort_label: Option<String>,
    pub effort_levels: Vec<String>,
    pub default_effort: String,
    pub supports_resume: bool,
}

/// Returns provider-specific permissions, effort/reasoning levels, and resume capability.
/// Every AI agent CLI has different real flags & options (Claude Code != Codex != Antigravity != OpenCode != Gemini).
pub fn provider_capabilities(provider: &AgentProviderKind) -> ProviderCapabilities {
    match provider {
        AgentProviderKind::ClaudeCodeCli => ProviderCapabilities {
            permission_label: "Permission mode".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Manual".into(),
                    cli_value: "default".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::AcceptEdits,
                    label: "Accept edits".into(),
                    cli_value: "acceptEdits".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Plan".into(),
                    cli_value: "plan".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::Auto,
                    label: "Auto".into(),
                    cli_value: "auto".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Bypass permissions".into(),
                    cli_value: "bypassPermissions".into(),
                },
            ],
            effort_label: Some("Effort".into()),
            effort_levels: vec![
                "Default".into(),
                "Low".into(),
                "Medium".into(),
                "High".into(),
                "Xhigh".into(),
                "Max".into(),
            ],
            default_effort: "Medium".into(),
            supports_resume: true,
        },
        AgentProviderKind::AntigravityCli => ProviderCapabilities {
            permission_label: "Antigravity approval".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Review edits".into(),
                    cli_value: "accept-edits".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Plan only".into(),
                    cli_value: "plan".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::Auto,
                    label: "Auto".into(),
                    cli_value: "auto".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Full autopilot".into(),
                    cli_value: "autopilot".into(),
                },
            ],
            effort_label: Some("Thinking".into()),
            effort_levels: vec![
                "Default".into(),
                "Low".into(),
                "Medium".into(),
                "High".into(),
                "Xhigh".into(),
            ],
            default_effort: "Low".into(),
            supports_resume: true,
        },
        AgentProviderKind::CodexCli => ProviderCapabilities {
            permission_label: "Approval & sandbox".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Suggest (ask)".into(),
                    cli_value: "untrusted".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::AcceptEdits,
                    label: "On-request".into(),
                    cli_value: "on-request".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::Auto,
                    label: "Full auto (workspace)".into(),
                    cli_value: "full-auto".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Danger full-access".into(),
                    cli_value: "never".into(),
                },
            ],
            effort_label: Some("Reasoning effort".into()),
            effort_levels: vec![
                "Minimal".into(),
                "Low".into(),
                "Medium".into(),
                "High".into(),
                "Xhigh".into(),
            ],
            default_effort: "Medium".into(),
            supports_resume: true,
        },
        AgentProviderKind::OpenCodeCli => ProviderCapabilities {
            permission_label: "OpenCode agent".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Ask".into(),
                    cli_value: "ask".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Plan".into(),
                    cli_value: "plan".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Build".into(),
                    cli_value: "build".into(),
                },
            ],
            effort_label: Some("Variant".into()),
            effort_levels: vec!["Default".into(), "High".into(), "Max".into()],
            default_effort: "Default".into(),
            supports_resume: true,
        },
        AgentProviderKind::GeminiCli => ProviderCapabilities {
            permission_label: "Approval mode".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Confirm tools".into(),
                    cli_value: "default".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::AcceptEdits,
                    label: "Auto-edit".into(),
                    cli_value: "auto_edit".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "YOLO (auto-approve)".into(),
                    cli_value: "yolo".into(),
                },
            ],
            effort_label: Some("Thinking budget".into()),
            effort_levels: vec!["Default".into(), "Low".into(), "High".into()],
            default_effort: "Default".into(),
            supports_resume: false,
        },
        AgentProviderKind::GitHubCopilotCli => ProviderCapabilities {
            permission_label: "Copilot tools".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Confirm".into(),
                    cli_value: "ask".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Allow all tools".into(),
                    cli_value: "allow-all".into(),
                },
            ],
            effort_label: None,
            effort_levels: Vec::new(),
            default_effort: String::new(),
            supports_resume: false,
        },
        AgentProviderKind::HermesCli => ProviderCapabilities {
            permission_label: "Hermes mode".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Confirm".into(),
                    cli_value: "default".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Safe mode".into(),
                    cli_value: "safe-mode".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "YOLO (--yolo)".into(),
                    cli_value: "yolo".into(),
                },
            ],
            effort_label: Some("Reasoning".into()),
            effort_levels: vec![
                "Default".into(),
                "Low".into(),
                "Medium".into(),
                "High".into(),
            ],
            default_effort: "Medium".into(),
            supports_resume: true,
        },
        AgentProviderKind::OmpCli | AgentProviderKind::PiCli => ProviderCapabilities {
            permission_label: "Agent tools".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Ask".into(),
                    cli_value: "ask".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Auto tools".into(),
                    cli_value: "auto".into(),
                },
            ],
            effort_label: Some("Thinking".into()),
            effort_levels: vec!["Default".into(), "Low".into(), "Medium".into(), "High".into()],
            default_effort: "Default".into(),
            supports_resume: true,
        },
        AgentProviderKind::DshTuiCli => ProviderCapabilities {
            permission_label: "DSH Policy".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Read Only".into(),
                    cli_value: "read-only".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::AcceptEdits,
                    label: "Workspace Write".into(),
                    cli_value: "workspace-write".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Full Access".into(),
                    cli_value: "danger-full-access".into(),
                },
            ],
            effort_label: Some("Kernel".into()),
            effort_levels: vec!["Default".into(), "DSH".into(), "Claude".into(), "Codex".into()],
            default_effort: "Default".into(),
            supports_resume: true,
        },
        AgentProviderKind::NativeOllamaLocal => ProviderCapabilities {
            permission_label: "Local tools".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Chat only".into(),
                    cli_value: "chat".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::Auto,
                    label: "Local tools".into(),
                    cli_value: "tools".into(),
                },
            ],
            effort_label: None,
            effort_levels: Vec::new(),
            default_effort: String::new(),
            supports_resume: false,
        },
        _ => ProviderCapabilities {
            permission_label: "Tool policy".into(),
            permissions: vec![
                PermissionOption {
                    policy: AgentPermissionPolicy::ReadOnlyPlan,
                    label: "Chat only".into(),
                    cli_value: "chat".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::AskOnWriteAndExec,
                    label: "Ask before write".into(),
                    cli_value: "ask".into(),
                },
                PermissionOption {
                    policy: AgentPermissionPolicy::BypassPermissions,
                    label: "Auto tools".into(),
                    cli_value: "auto".into(),
                },
            ],
            effort_label: Some("Reasoning".into()),
            effort_levels: vec!["Default".into(), "Low".into(), "Medium".into(), "High".into()],
            default_effort: "Default".into(),
            supports_resume: false,
        },
    }
}

pub fn policy_label_for_provider(
    provider: &AgentProviderKind,
    policy: AgentPermissionPolicy,
) -> String {
    let caps = provider_capabilities(provider);
    caps.permissions
        .iter()
        .find(|p| p.policy == policy)
        .or_else(|| caps.permissions.first())
        .map(|p| p.label.clone())
        .unwrap_or_else(|| "Manual".to_string())
}

pub fn policy_cli_value_for_provider(
    provider: &AgentProviderKind,
    policy: AgentPermissionPolicy,
) -> String {
    let caps = provider_capabilities(provider);
    caps.permissions
        .iter()
        .find(|p| p.policy == policy)
        .or_else(|| caps.permissions.first())
        .map(|p| p.cli_value.clone())
        .unwrap_or_else(|| "default".to_string())
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_relative_age(epoch_secs: u64) -> String {
    let now = now_epoch_secs();
    if epoch_secs == 0 || epoch_secs >= now {
        return "now".to_string();
    }
    let diff = now - epoch_secs;
    if diff < 60 {
        format!("{diff}s")
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86_400)
    }
}

/// Discovers installed CLI providers on this machine (Claude Code, Google Antigravity,
/// Codex CLI, OpenCode, Gemini CLI, GitHub Copilot, Qwen, Kimi, Grok) plus BYOM providers.
pub fn discover_synced_providers() -> Vec<SyncedProviderEntry> {
    let cli_specs: &[(&str, AgentProviderKind, &str, &str, &str)] = &[
        (
            "claude",
            AgentProviderKind::ClaudeCodeCli,
            "Claude Code",
            "CC",
            "brands/claude.png",
        ),
        (
            "agy",
            AgentProviderKind::AntigravityCli,
            "Google Antigravity",
            "AG",
            "brands/antigravity.png",
        ),
        (
            "codex",
            AgentProviderKind::CodexCli,
            "Codex CLI",
            "CX",
            "brands/openai.png",
        ),
        (
            "opencode",
            AgentProviderKind::OpenCodeCli,
            "OpenCode",
            "OC",
            "fluxicon/brand-opencode.svg",
        ),
        (
            "gh",
            AgentProviderKind::GitHubCopilotCli,
            "GitHub Copilot",
            "GH",
            "brands/copilot.png",
        ),
        (
            "hermes",
            AgentProviderKind::HermesCli,
            "Hermes Agent",
            "HM",
            "brands/hermes.png",
        ),
        (
            "omp",
            AgentProviderKind::OmpCli,
            "Oh My Pi (OMP)",
            "OM",
            "brands/omp.png",
        ),
        (
            "pi",
            AgentProviderKind::PiCli,
            "Pi Coding Agent",
            "PI",
            "brands/pi.png",
        ),
        (
            "gemini",
            AgentProviderKind::GeminiCli,
            "Gemini CLI",
            "GM",
            "brands/gemini.png",
        ),
        (
            "qwen",
            AgentProviderKind::QwenCodeCli,
            "Qwen Code",
            "QW",
            "brands/qwen.png",
        ),
        (
            "kimi",
            AgentProviderKind::KimiCli,
            "Kimi CLI",
            "KM",
            "brands/kimi.png",
        ),
        (
            "grok",
            AgentProviderKind::GrokCli,
            "Grok CLI",
            "GK",
            "brands/grok.png",
        ),
        (
            "goose",
            AgentProviderKind::GooseCli,
            "Goose",
            "GS",
            "brands/goose.png",
        ),
        (
            "aider",
            AgentProviderKind::AiderCli,
            "Aider",
            "AI",
            "fluxicon/square-terminal.svg",
        ),
        (
            "cursor-agent",
            AgentProviderKind::CursorAgentCli,
            "Cursor Agent",
            "CR",
            "brands/cursor.png",
        ),
        (
            "dsh-tui",
            AgentProviderKind::DshTuiCli,
            "DSH TUI (3 Kernels)",
            "DS",
            "fluxicon/square-terminal.svg",
        ),
    ];

    let mut installed = Vec::new();
    let mut not_installed = Vec::new();
    for &(bin, ref kind, name, badge, icon) in cli_specs {
        let status = probe_cli_readiness(bin);
        let (is_ready, bin_path) = match status {
            ReadinessStatus::Ready(p) | ReadinessStatus::NeedsLogin(p) => (true, Some(p)),
            _ => (false, None),
        };
        let entry = SyncedProviderEntry {
            kind: kind.clone(),
            display_name: name.to_string(),
            badge: badge.to_string(),
            icon_asset: icon.to_string(),
            installed: is_ready,
            binary_path: bin_path,
        };
        if is_ready {
            installed.push(entry);
        } else {
            not_installed.push(entry);
        }
    }

    // Only real installed CLI agents appear as installed; BYOK connections are loaded exclusively
    // from user-configured Settings -> Connections (zero fake hardcoded BYOM entries).
    installed.extend(not_installed);
    installed
}

fn read_claude_settings_json() -> Option<Value> {
    let home = user_home()?;
    let path = home.join(".claude").join("settings.json");
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn pretty_override_name(raw: &str) -> String {
    if raw.eq_ignore_ascii_case("claude-fable-5-2") {
        return "Fable 5.2".to_string();
    }
    raw.to_string()
}

/// Fast local-loopback GET `/v1/models` against e.g. `http://127.0.0.1:3425` (max 350ms timeout).
fn fetch_local_gateway_models(base_url: &str, auth_token: Option<&str>) -> Vec<(String, String)> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let Some(host_port) = trimmed.strip_prefix("http://") else {
        return Vec::new();
    };
    let host_only = host_port.split('/').next().unwrap_or(host_port);
    // Only probe local loopback gateways to stay instant and safe.
    if !host_only.starts_with("127.0.0.1") && !host_only.starts_with("localhost") {
        return Vec::new();
    }
    let Ok(mut addrs) = host_only.to_socket_addrs() else {
        return Vec::new();
    };
    let Some(addr) = addrs.next() else {
        return Vec::new();
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return Vec::new();
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    let mut req = format!(
        "GET /v1/models HTTP/1.1\r\nHost: {host_only}\r\nAccept: application/json\r\nConnection: close\r\n"
    );
    if let Some(tok) = auth_token {
        if !tok.trim().is_empty() {
            req.push_str(&format!("Authorization: Bearer {}\r\nx-api-key: {}\r\n", tok.trim(), tok.trim()));
        }
    }
    req.push_str("\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    let _ = stream.take(128 * 1024).read_to_end(&mut buf);
    let raw = String::from_utf8_lossy(&buf);
    let Some((_, body)) = raw.split_once("\r\n\r\n") else {
        return Vec::new();
    };
    // Handle chunked or plain JSON body by locating first '{' and last '}'
    let Some(start) = body.find('{') else {
        return Vec::new();
    };
    let Some(end) = body.rfind('}') else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&body[start..=end]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = val.get("data").and_then(|d| d.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                let display = item
                    .get("display_name")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())
                    .map(|n| format!("{n} ({id})"))
                    .unwrap_or_else(|| id.to_string());
                out.push((id.to_string(), display));
            }
        }
    }
    out
}

/// Reads default Claude Code settings from `~/.claude/settings.json` so Nakroth starts synced.
pub fn sync_claude_defaults() -> SyncedDefaults {
    let mut defaults = SyncedDefaults {
        model_label: "Default (recommended)".to_string(),
        model_id: String::new(),
        policy: AgentPermissionPolicy::BypassPermissions,
        effort: "Medium".to_string(),
    };
    let Some(val) = read_claude_settings_json() else {
        return defaults;
    };
    if let Some(mode) = val
        .get("permissions")
        .and_then(|p| p.get("defaultMode"))
        .and_then(|m| m.as_str())
    {
        defaults.policy = match mode {
            "bypassPermissions" => AgentPermissionPolicy::BypassPermissions,
            "acceptEdits" => AgentPermissionPolicy::AcceptEdits,
            "plan" => AgentPermissionPolicy::ReadOnlyPlan,
            "auto" => AgentPermissionPolicy::Auto,
            _ => AgentPermissionPolicy::AskOnWriteAndExec,
        };
    }
    if let Some(env) = val.get("env") {
        if let Some(sonnet) = env.get("ANTHROPIC_DEFAULT_SONNET_MODEL").and_then(|v| v.as_str()) {
            if !sonnet.trim().is_empty() {
                defaults.model_id = sonnet.trim().to_string();
                defaults.model_label = format!("{} (sonnet)", sonnet.trim());
            }
        }
    }
    if let Some(picker) = val
        .get("modelPicker")
        .and_then(|p| p.get("options"))
        .and_then(|o| o.as_array())
    {
        if let Some(first) = picker.first() {
            let model = first.get("model").and_then(|v| v.as_str()).unwrap_or("");
            let label = first.get("label").and_then(|v| v.as_str()).unwrap_or(model);
            if !model.is_empty() && defaults.model_id.is_empty() {
                defaults.model_id = model.to_string();
                defaults.model_label = format!("{label} ({model})");
            }
        }
    }
    defaults
}

/// Synchronizes the exact model list for a given provider directly from its real local config
/// (`~/.claude/settings.json` + local gateway `/v1/models`, `~/.codex/config.toml`,
/// `~/.config/opencode/opencode.json`, etc.).
pub fn sync_models_for_provider(provider: &AgentProviderKind) -> Vec<SyncedModelOption> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push_unique = |id: String, label: String, desc: Option<String>, prov: AgentProviderKind| {
        let key = if id.trim().is_empty() {
            format!("label:{}", label.trim().to_ascii_lowercase())
        } else {
            format!("id:{}", id.trim().to_ascii_lowercase())
        };
        if seen.insert(key) {
            out.push(SyncedModelOption {
                id,
                label,
                description: desc,
                provider: prov,
            });
        }
    };

    match provider {
        AgentProviderKind::ClaudeCodeCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                None,
                AgentProviderKind::ClaudeCodeCli,
            );
            if let Some(val) = read_claude_settings_json() {
                let env = val.get("env");
                if let Some(opus) = env
                    .and_then(|e| e.get("ANTHROPIC_DEFAULT_OPUS_MODEL"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    push_unique(
                        opus.trim().to_string(),
                        format!("{} (opus)", opus.trim()),
                        Some("opus".to_string()),
                        AgentProviderKind::ClaudeCodeCli,
                    );
                }
                if let Some(overrides) = val.get("modelOverrides").and_then(|v| v.as_object()) {
                    for (k, v) in overrides {
                        let model_id = v.as_str().unwrap_or(k).to_string();
                        push_unique(
                            model_id,
                            pretty_override_name(k),
                            Some("override".to_string()),
                            AgentProviderKind::ClaudeCodeCli,
                        );
                    }
                }
                if let Some(sonnet) = env
                    .and_then(|e| e.get("ANTHROPIC_DEFAULT_SONNET_MODEL"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    push_unique(
                        sonnet.trim().to_string(),
                        format!("{} (sonnet)", sonnet.trim()),
                        Some("sonnet".to_string()),
                        AgentProviderKind::ClaudeCodeCli,
                    );
                }
                if let Some(haiku) = env
                    .and_then(|e| e.get("ANTHROPIC_DEFAULT_HAIKU_MODEL"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    push_unique(
                        haiku.trim().to_string(),
                        format!("{} (haiku)", haiku.trim()),
                        Some("haiku".to_string()),
                        AgentProviderKind::ClaudeCodeCli,
                    );
                }
                // Live local gateway /v1/models (e.g. magpie / local proxy at ANTHROPIC_BASE_URL)
                if let Some(base_url) = env
                    .and_then(|e| e.get("ANTHROPIC_BASE_URL"))
                    .and_then(|v| v.as_str())
                {
                    let auth = env
                        .and_then(|e| e.get("ANTHROPIC_AUTH_TOKEN"))
                        .or_else(|| env.and_then(|e| e.get("ANTHROPIC_API_KEY")))
                        .and_then(|v| v.as_str());
                    for (gid, glabel) in fetch_local_gateway_models(base_url, auth) {
                        push_unique(
                            gid,
                            glabel,
                            Some("gateway".to_string()),
                            AgentProviderKind::ClaudeCodeCli,
                        );
                    }
                }
                // Explicit modelPicker.options from ~/.claude/settings.json
                if let Some(options) = val
                    .get("modelPicker")
                    .and_then(|p| p.get("options"))
                    .and_then(|o| o.as_array())
                {
                    for opt in options {
                        let model_id = opt.get("model").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let label = opt.get("label").and_then(|v| v.as_str()).unwrap_or(model_id).trim();
                        let desc = opt.get("description").and_then(|v| v.as_str()).map(|s| s.to_string());
                        if !model_id.is_empty() {
                            let full_lbl = if label.contains(model_id) {
                                label.to_string()
                            } else {
                                format!("{label} ({model_id})")
                            };
                            push_unique(
                                model_id.to_string(),
                                full_lbl,
                                desc,
                                AgentProviderKind::ClaudeCodeCli,
                            );
                        }
                    }
                }
                // Capabilities map models
                if let Some(caps) = env
                    .and_then(|e| e.get("CLAUDE_CODE_MODEL_CAPABILITIES"))
                    .and_then(|v| v.as_str())
                {
                    for part in caps.split(';') {
                        if let Some((mid, _)) = part.split_once('=') {
                            let mid = mid.trim();
                            if !mid.is_empty() {
                                push_unique(
                                    mid.to_string(),
                                    mid.to_string(),
                                    Some("claude".to_string()),
                                    AgentProviderKind::ClaudeCodeCli,
                                );
                            }
                        }
                    }
                }
            }
            drop(push_unique);
            if out.len() <= 1 {
                for m in ["claude-sonnet-4-6", "claude-opus-4-6", "claude-haiku-4-5"] {
                    out.push(SyncedModelOption {
                        id: m.to_string(),
                        label: m.to_string(),
                        description: None,
                        provider: AgentProviderKind::ClaudeCodeCli,
                    });
                }
            }
        }
        AgentProviderKind::AntigravityCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                None,
                AgentProviderKind::AntigravityCli,
            );
            // 1. Live ACP-discovered models cached from `agy` sessions (when available)
            for (id, lbl) in load_agy_live_models_cache() {
                push_unique(
                    id,
                    lbl,
                    Some("agy ACP (Live)".to_string()),
                    AgentProviderKind::AntigravityCli,
                );
            }
            // 2. Curated fallback catalog so offline / fresh installs always work
            for (id, lbl) in [
                ("gemini-4-neon-low", "Gemini 4 Neon (Low — Fast)"),
                ("gemini-4-neon-medium", "Gemini 4 Neon (Medium)"),
                ("gemini-4-neon-high", "Gemini 4 Neon (High)"),
                ("gemini-3.8-flash-low", "Gemini 3.8 Flash (Low — Fastest)"),
                ("gemini-3.8-flash-medium", "Gemini 3.8 Flash (Medium)"),
                ("gemini-4-argon-low", "Gemini 4 Argon (Low)"),
                ("gemini-4-argon-medium", "Gemini 4 Argon (Medium)"),
                ("gemini-4-hydrogen-low", "Gemini 4 Hydrogen (Low)"),
                ("gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"),
                ("claude-opus-5-5-low", "Claude Opus 5.5 (Low)"),
                ("claude-opus-5-5-medium", "Claude Opus 5.5 (Medium)"),
                ("claude-sonnet-5-5-low", "Claude Sonnet 5.5 (Low)"),
                ("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"),
                ("gpt-oss-120b-medium", "GPT-OSS 120B (Medium)"),
            ] {
                push_unique(
                    id.to_string(),
                    lbl.to_string(),
                    Some("agy CLI".to_string()),
                    AgentProviderKind::AntigravityCli,
                );
            }
        }
        AgentProviderKind::CodexCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                None,
                AgentProviderKind::CodexCli,
            );
            if let Some(home) = user_home() {
                let codex_dir = home.join(".codex");
                // 1. Strict root-section `model = "..."` from ~/.codex/config.toml
                if let Ok(raw) = fs::read_to_string(codex_dir.join("config.toml")) {
                    if let Some(cfg_model) = parse_codex_root_model(&raw) {
                        push_unique(
                            cfg_model.clone(),
                            format!("{cfg_model} (codex config)"),
                            Some("~/.codex/config.toml".to_string()),
                            AgentProviderKind::CodexCli,
                        );
                    }
                }
                // 2. Full visible model catalog from ~/.codex/models_cache.json
                let cached = parse_codex_models_cache_file(&codex_dir.join("models_cache.json"));
                let had_cache = !cached.is_empty();
                for entry in cached {
                    let desc = if entry.reasoning_levels.is_empty() {
                        "Codex Cache".to_string()
                    } else {
                        format!("Codex · {}", entry.reasoning_levels.join("/"))
                    };
                    push_unique(
                        entry.slug,
                        entry.display_name,
                        Some(desc),
                        AgentProviderKind::CodexCli,
                    );
                }
                // 3. Minimal fallback only if cache was unavailable / empty
                if !had_cache {
                    for m in ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-5.3-codex", "o3", "o4-mini"] {
                        push_unique(
                            m.to_string(),
                            m.to_string(),
                            Some("codex".to_string()),
                            AgentProviderKind::CodexCli,
                        );
                    }
                }
            } else {
                for m in ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-5.3-codex", "o3", "o4-mini"] {
                    push_unique(
                        m.to_string(),
                        m.to_string(),
                        Some("codex".to_string()),
                        AgentProviderKind::CodexCli,
                    );
                }
            }
        }
        AgentProviderKind::OpenCodeCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                Some("Default".to_string()),
                AgentProviderKind::OpenCodeCli,
            );
            if let Some(home) = user_home() {
                for fname in ["opencode.json", "opencode.jsonc"] {
                    let oc_path = home.join(".config").join("opencode").join(fname);
                    let Ok(raw) = fs::read_to_string(&oc_path) else {
                        continue;
                    };
                    let cleaned = strip_jsonc_line_comments(&raw);
                    let Ok(val) = serde_json::from_str::<Value>(&cleaned) else {
                        continue;
                    };
                    for key in ["model", "small_model"] {
                        if let Some(m) = val.get(key).and_then(|v| v.as_str()) {
                            let m = m.trim();
                            if !m.is_empty() {
                                push_unique(
                                    m.to_string(),
                                    format!("{m} ({key})"),
                                    Some("Configured Default".to_string()),
                                    AgentProviderKind::OpenCodeCli,
                                );
                            }
                        }
                    }
                    // Parse `provider` and `providers` objects grouped by provider name
                    for root_key in ["provider", "providers"] {
                        if let Some(prov_map) = val.get(root_key).and_then(|v| v.as_object()) {
                            let mut prov_keys: Vec<&String> = prov_map.keys().collect();
                            prov_keys.sort();
                            for prov_key in prov_keys {
                                let Some(prov_val) = prov_map.get(prov_key) else {
                                    continue;
                                };
                                let prov_label = prov_val
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(prov_key.as_str())
                                    .to_string();
                                if let Some(models_obj) =
                                    prov_val.get("models").and_then(|v| v.as_object())
                                {
                                    let mut model_keys: Vec<&String> = models_obj.keys().collect();
                                    model_keys.sort();
                                    for mk in model_keys {
                                        let mval = models_obj.get(mk);
                                        let full_id = format!("{prov_key}/{mk}");
                                        let display = mval
                                            .and_then(|v| v.get("name"))
                                            .and_then(|v| v.as_str())
                                            .map(str::trim)
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(mk.as_str())
                                            .to_string();
                                        push_unique(
                                            full_id,
                                            display,
                                            Some(prov_label.clone()),
                                            AgentProviderKind::OpenCodeCli,
                                        );
                                    }
                                } else if let Some(models_arr) =
                                    prov_val.get("models").and_then(|v| v.as_array())
                                {
                                    for item in models_arr {
                                        let id_opt = item
                                            .as_str()
                                            .or_else(|| item.get("id").and_then(|v| v.as_str()));
                                        if let Some(mk) = id_opt.map(str::trim).filter(|s| !s.is_empty()) {
                                            let full_id = if mk.starts_with(&format!("{prov_key}/")) {
                                                mk.to_string()
                                            } else {
                                                format!("{prov_key}/{mk}")
                                            };
                                            let display = item
                                                .get("name")
                                                .and_then(|v| v.as_str())
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                                .unwrap_or(mk)
                                                .to_string();
                                            push_unique(
                                                full_id,
                                                display,
                                                Some(prov_label.clone()),
                                                AgentProviderKind::OpenCodeCli,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // Also pick up custom agent model pins
                    for ag_key in ["agent", "agents"] {
                        if let Some(ag_map) = val.get(ag_key).and_then(|v| v.as_object()) {
                            for (ag_name, ag_val) in ag_map {
                                if let Some(m) = ag_val.get("model").and_then(|v| v.as_str()) {
                                    let m = m.trim();
                                    if !m.is_empty() {
                                        let prov_hint = m
                                            .split('/')
                                            .next()
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or("Agents");
                                        push_unique(
                                            m.to_string(),
                                            format!("{m} (agent:{ag_name})"),
                                            Some(prov_hint.to_string()),
                                            AgentProviderKind::OpenCodeCli,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }
        AgentProviderKind::PiCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                Some("Default".to_string()),
                provider.clone(),
            );
            if let Some(home) = user_home() {
                let pi_dir = home.join(".pi").join("agent");
                // 1. Default provider + model from ~/.pi/agent/settings.json
                if let Ok(raw_settings) = fs::read_to_string(pi_dir.join("settings.json")) {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw_settings) {
                        let def_prov = val
                            .get("defaultProvider")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("");
                        let def_mod = val
                            .get("defaultModel")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("");
                        if !def_mod.is_empty() {
                            let full_id = if !def_prov.is_empty()
                                && !def_mod.starts_with(&format!("{def_prov}/"))
                            {
                                format!("{def_prov}/{def_mod}")
                            } else {
                                def_mod.to_string()
                            };
                            push_unique(
                                full_id.clone(),
                                format!("{full_id} (pi default)"),
                                Some("Pi Default".to_string()),
                                provider.clone(),
                            );
                        }
                    }
                }
                // 2. Real Pi model catalog from ~/.pi/agent/models.json (strictly isolated from ~/.omp!)
                if let Ok(raw) = fs::read_to_string(pi_dir.join("models.json")) {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        if let Some(prov_map) = val
                            .get("providers")
                            .and_then(|v| v.as_object())
                            .or_else(|| val.as_object())
                        {
                            for (prov_key, prov_val) in prov_map {
                                let prov_label = prov_val
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(prov_key.as_str())
                                    .to_string();
                                if let Some(models_arr) =
                                    prov_val.get("models").and_then(|v| v.as_array())
                                {
                                    for item in models_arr {
                                        let id_opt = item
                                            .as_str()
                                            .or_else(|| item.get("id").and_then(|v| v.as_str()));
                                        if let Some(raw_id) =
                                            id_opt.map(str::trim).filter(|s| !s.is_empty())
                                        {
                                            let full_id =
                                                if raw_id.starts_with(&format!("{prov_key}/")) {
                                                    raw_id.to_string()
                                                } else {
                                                    format!("{prov_key}/{raw_id}")
                                                };
                                            let display = item
                                                .get("name")
                                                .and_then(|v| v.as_str())
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                                .unwrap_or(raw_id)
                                                .to_string();
                                            push_unique(
                                                full_id,
                                                display,
                                                Some(prov_label.clone()),
                                                provider.clone(),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        AgentProviderKind::OmpCli => {
            push_unique(
                String::new(),
                "Default (recommended)".to_string(),
                Some("Default".to_string()),
                provider.clone(),
            );
            if let Some(home) = user_home() {
                // 1. Configured roles in ~/.omp/agent/config.yml
                let omp_cfg = home.join(".omp").join("agent").join("config.yml");
                if let Ok(raw_cfg) = fs::read_to_string(&omp_cfg) {
                    if let Ok(cfg_val) = serde_yaml::from_str::<Value>(&raw_cfg) {
                        if let Some(roles) = cfg_val.get("modelRoles").and_then(|v| v.as_object()) {
                            for (role, val) in roles {
                                if let Some(m) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                                    // Strip optional `:low` / `:high` suffix from model ID if needed
                                    let clean_id = m.split(':').next().unwrap_or(m).trim();
                                    push_unique(
                                        clean_id.to_string(),
                                        format!("{m} (role:{role})"),
                                        Some("Configured Roles".to_string()),
                                        provider.clone(),
                                    );
                                }
                            }
                        }
                    }
                }

                // 2. Full per-provider catalog in ~/.omp/agent/models.yml, models.json, or ~/.pi/agent/models.json
                let catalog_paths = [
                    home.join(".omp").join("agent").join("models.yml"),
                    home.join(".omp").join("agent").join("models.yaml"),
                    home.join(".omp").join("agent").join("models.json"),
                    home.join(".pi").join("agent").join("models.json"),
                ];
                for cat_path in catalog_paths {
                    let Ok(raw) = fs::read_to_string(&cat_path) else {
                        continue;
                    };
                    let parsed_opt: Option<Value> = if cat_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
                    {
                        serde_json::from_str(&raw).ok()
                    } else {
                        serde_yaml::from_str(&raw).ok()
                    };
                    let Some(val) = parsed_opt else {
                        continue;
                    };
                    let prov_map_opt = val
                        .get("providers")
                        .and_then(|v| v.as_object())
                        .or_else(|| val.as_object());
                    if let Some(prov_map) = prov_map_opt {
                        for (prov_key, prov_val) in prov_map {
                            let prov_label = prov_val
                                .get("name")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .unwrap_or(prov_key.as_str())
                                .to_string();
                            if let Some(models_arr) =
                                prov_val.get("models").and_then(|v| v.as_array())
                            {
                                for item in models_arr {
                                    let id_opt = item
                                        .as_str()
                                        .or_else(|| item.get("id").and_then(|v| v.as_str()));
                                    if let Some(raw_id) = id_opt.map(str::trim).filter(|s| !s.is_empty()) {
                                        let full_id = if raw_id.starts_with(&format!("{prov_key}/"))
                                            || raw_id.contains('/')
                                        {
                                            raw_id.to_string()
                                        } else {
                                            format!("{prov_key}/{raw_id}")
                                        };
                                        let display = item
                                            .get("name")
                                            .and_then(|v| v.as_str())
                                            .map(str::trim)
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(raw_id)
                                            .to_string();
                                        push_unique(
                                            full_id,
                                            display,
                                            Some(prov_label.clone()),
                                            provider.clone(),
                                        );
                                    }
                                }
                            } else if let Some(models_obj) =
                                prov_val.get("models").and_then(|v| v.as_object())
                            {
                                for (mk, mval) in models_obj {
                                    let full_id = if mk.contains('/') {
                                        mk.clone()
                                    } else {
                                        format!("{prov_key}/{mk}")
                                    };
                                    let display = mval
                                        .get("name")
                                        .and_then(|v| v.as_str())
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(mk.as_str())
                                        .to_string();
                                    push_unique(
                                        full_id,
                                        display,
                                        Some(prov_label.clone()),
                                        provider.clone(),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        AgentProviderKind::GeminiCli => {
            for m in [
                "Default (recommended)",
                "gemini-2.5-pro",
                "gemini-2.5-flash",
                "gemini-2.5-flash-lite",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("Gemini CLI".to_string()),
                    AgentProviderKind::GeminiCli,
                );
            }
        }
        AgentProviderKind::GitHubCopilotCli => {
            for m in [
                "Default (recommended)",
                "claude-sonnet-4.6",
                "claude-opus-4.6",
                "gpt-5.3-codex",
                "o4-mini",
                "gemini-3-pro",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("GitHub Copilot".to_string()),
                    AgentProviderKind::GitHubCopilotCli,
                );
            }
        }
        AgentProviderKind::CursorAgentCli => {
            for m in [
                "Default (recommended)",
                "claude-sonnet-4.6",
                "claude-opus-4.6",
                "gpt-5.3-codex",
                "gemini-3-pro",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("Cursor CLI".to_string()),
                    AgentProviderKind::CursorAgentCli,
                );
            }
        }
        AgentProviderKind::QwenCodeCli => {
            for m in [
                "Default (recommended)",
                "qwen3-coder-plus",
                "qwen3-coder-480b-a35b",
                "qwen3-235b-a22b",
                "qwen2.5-coder-32b-instruct",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("Qwen Code".to_string()),
                    AgentProviderKind::QwenCodeCli,
                );
            }
        }
        AgentProviderKind::KimiCli => {
            for m in [
                "Default (recommended)",
                "kimi-k2-thinking",
                "kimi-k2-0905-preview",
                "kimi-k2-turbo-preview",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("Kimi CLI".to_string()),
                    AgentProviderKind::KimiCli,
                );
            }
        }
        AgentProviderKind::GrokCli => {
            for m in [
                "Default (recommended)",
                "grok-code-fast-1",
                "grok-4",
                "grok-4-fast",
                "grok-3-mini",
            ] {
                push_unique(
                    if m.starts_with("Default") { String::new() } else { m.to_string() },
                    m.to_string(),
                    Some("xAI Grok".to_string()),
                    AgentProviderKind::GrokCli,
                );
            }
        }
        AgentProviderKind::NativeOllamaLocal => {
            let live = fetch_ollama_local_models();
            if !live.is_empty() {
                for m in live {
                    push_unique(
                        m.clone(),
                        m,
                        Some("Ollama Local (Live)".to_string()),
                        AgentProviderKind::NativeOllamaLocal,
                    );
                }
            } else {
                for m in ["qwen2.5-coder:14b", "qwen2.5-coder:7b", "deepseek-r1:14b", "llama3.3"] {
                    push_unique(
                        m.to_string(),
                        m.to_string(),
                        Some("Ollama Local".to_string()),
                        AgentProviderKind::NativeOllamaLocal,
                    );
                }
            }
        }
        AgentProviderKind::NativeAnthropic => {
            for m in ["claude-sonnet-4-6", "claude-opus-4-6", "claude-haiku-4-5"] {
                push_unique(m.to_string(), m.to_string(), Some("anthropic".to_string()), provider.clone());
            }
        }
        AgentProviderKind::NativeOpenAi => {
            for m in ["gpt-6.2-sol", "gpt-5.3-codex", "o3", "o4-mini", "gpt-4.1"] {
                push_unique(m.to_string(), m.to_string(), Some("openai".to_string()), provider.clone());
            }
        }
        AgentProviderKind::NativeGemini => {
            for m in ["gemini-3-pro", "gemini-2.5-pro", "gemini-2.5-flash"] {
                push_unique(m.to_string(), m.to_string(), Some("gemini".to_string()), provider.clone());
            }
        }
        AgentProviderKind::NativeDeepSeek => {
            for m in ["deepseek-reasoner", "deepseek-chat"] {
                push_unique(m.to_string(), m.to_string(), Some("deepseek".to_string()), provider.clone());
            }
        }
        AgentProviderKind::DshTuiCli => {
            let active_kernel = user_home()
                .and_then(|h| fs::read_to_string(h.join(".dsh-tui").join("kernel.json")).ok())
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("backend").and_then(|b| b.as_str()).map(str::to_string))
                .unwrap_or_else(|| "dsh".to_string());
            push_unique(
                String::new(),
                format!("Default (Kernel: {active_kernel})"),
                Some("dsh-tui".to_string()),
                AgentProviderKind::DshTuiCli,
            );
            for (id, lbl) in [
                ("backend:dsh", "Kernel: DSH (dsh-core)"),
                ("backend:claude", "Kernel: Claude Code"),
                ("backend:codex", "Kernel: Codex CLI"),
                ("deepseek-chat", "deepseek-chat (DSH)"),
                ("deepseek-reasoner", "deepseek-reasoner (DSH)"),
            ] {
                push_unique(
                    id.to_string(),
                    lbl.to_string(),
                    Some("dsh-tui".to_string()),
                    AgentProviderKind::DshTuiCli,
                );
            }
        }
        _ => {
            push_unique(String::new(), "Default (recommended)".to_string(), None, provider.clone());
        }
    }

    out
}

fn strip_jsonc_line_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.lines() {
        let mut in_str = false;
        let mut escaped = false;
        let chars: Vec<char> = line.chars().collect();
        let mut cut = chars.len();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if in_str {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_str = false;
                }
            } else if c == '"' {
                in_str = true;
            } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
                cut = i;
                break;
            }
            i += 1;
        }
        for c in &chars[..cut] {
            out.push(*c);
        }
        out.push('\n');
    }
    out
}

/// Fast local-loopback GET `http://127.0.0.1:11434/api/tags` (300ms timeout) for installed Ollama models.
fn fetch_ollama_local_models() -> Vec<String> {
    let Ok(addr) = "127.0.0.1:11434".parse::<std::net::SocketAddr>() else {
        return Vec::new();
    };
    let timeout = Duration::from_millis(300);
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return Vec::new();
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = "GET /api/tags HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nAccept: application/json\r\nConnection: close\r\n\r\n";
    if stream.write_all(req.as_bytes()).is_err() {
        return Vec::new();
    }
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    let Some(idx) = resp.find("\r\n\r\n") else {
        return Vec::new();
    };
    let body = resp[idx + 4..].trim();
    let json_slice = body
        .find('{')
        .and_then(|s| body.rfind('}').map(|e| &body[s..=e]))
        .unwrap_or(body);
    let Ok(val) = serde_json::from_str::<Value>(json_slice) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(name) = item.get("name").and_then(|v| v.as_str()).map(str::trim) {
                if !name.is_empty() && !out.iter().any(|x| x == name) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

fn encode_claude_project_dir(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.chars()
        .map(|c| match c {
            ':' | '\\' | '/' | ' ' | '_' => '-',
            other => other,
        })
        .collect()
}

/// Strips injected XML/rule/system wrappers (`<project_rules>...</project_rules>`,
/// `<INSTRUCTIONS>...</INSTRUCTIONS>`, `<environment_context>...</environment_context>`,
/// `# AGENTS.md instructions for ...`) so Past Sessions displays the user's real prompt.
fn strip_injected_xml_block<'a>(mut s: &'a str, open_tag: &str, close_tag: &str) -> &'a str {
    loop {
        let t = s.trim_start();
        if !t.starts_with(open_tag) {
            return t;
        }
        if let Some(end_idx) = t.find(close_tag) {
            s = &t[end_idx + close_tag.len()..];
        } else {
            return "";
        }
    }
}

fn clean_session_title(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Strip leading injected rule/context/system XML blocks repeatedly
    loop {
        let before = s;
        for (open, close) in [
            ("<project_rules>", "</project_rules>"),
            ("<INSTRUCTIONS>", "</INSTRUCTIONS>"),
            ("<instructions>", "</instructions>"),
            ("<environment_context>", "</environment_context>"),
            ("<ENVIRONMENT_CONTEXT>", "</ENVIRONMENT_CONTEXT>"),
            ("<user_instructions>", "</user_instructions>"),
            ("<nakroth_memory>", "</nakroth_memory>"),
            ("<computer_use>", "</computer_use>"),
            ("<system-reminder>", "</system-reminder>"),
        ] {
            s = strip_injected_xml_block(s, open, close);
        }
        // Strip Codex `# AGENTS.md instructions for <path>` header lines
        if s.starts_with("# AGENTS.md instructions") {
            if let Some(nl) = s.find('\n') {
                s = s[nl + 1..].trim_start();
            } else {
                return None;
            }
        }
        if s == before {
            break;
        }
    }
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // Skip Claude/Codex internal XML/system command wrappers
    if s.starts_with("<local-command")
        || s.starts_with("<command-name>")
        || s.starts_with("<system-reminder>")
        || s.starts_with("<project_rules")
        || s.starts_with("<INSTRUCTIONS")
        || s.starts_with("<environment_context")
        || s.starts_with("<user_instructions")
        || s.starts_with("# AGENTS.md instructions")
        || s.starts_with("Caveat:")
        || s.starts_with("This session is being continued")
    {
        return None;
    }
    let line = s
        .lines()
        .map(str::trim)
        .find(|l| {
            !l.is_empty()
                && !l.starts_with("<project_rules")
                && !l.starts_with("</project_rules")
                && !l.starts_with("<INSTRUCTIONS")
                && !l.starts_with("</INSTRUCTIONS")
                && !l.starts_with("# AGENTS.md instructions")
        })?;
    let clean: String = line.chars().take(68).collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn extract_text_from_content(content: &Value) -> String {
    if let Some(s) = content.as_str() {
        return s.to_string();
    }
    if let Some(arr) = content.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                if !t.trim().is_empty() {
                    parts.push(t.trim().to_string());
                }
            }
        }
        return parts.join("\n");
    }
    String::new()
}

fn parse_claude_session_header(
    path: &Path,
    mtime_secs: u64,
    file_len: u64,
    project_root: &Path,
    project_encoded: &str,
) -> Option<SyncedPastSession> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("session")
        .to_string();
    let mut title: Option<String> = None;
    let mut summary_title: Option<String> = None;
    let mut cwd: Option<PathBuf> = None;
    let mut msg_count: usize = 0;

    for line in reader.lines().take(60).flatten() {
        let Ok(val) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(sid) = val.get("sessionId").and_then(|v| v.as_str()) {
            if !sid.is_empty() {
                session_id = sid.to_string();
            }
        }
        if cwd.is_none() {
            if let Some(c) = val.get("cwd").and_then(|v| v.as_str()) {
                cwd = Some(PathBuf::from(c));
            } else if let Some(c) = val
                .get("attachment")
                .and_then(|a| a.get("snapshot"))
                .and_then(|s| s.get("workingDirectory"))
                .and_then(|v| v.as_str())
            {
                cwd = Some(PathBuf::from(c));
            }
        }
        match val.get("type").and_then(|v| v.as_str()) {
            Some("summary") => {
                if let Some(sum) = val.get("summary").and_then(|v| v.as_str()) {
                    if let Some(clean) = clean_session_title(sum) {
                        summary_title = Some(clean);
                    }
                }
            }
            Some("user") => {
                msg_count += 1;
                if title.is_none() {
                    if let Some(content) = val.get("message").and_then(|m| m.get("content")) {
                        let txt = extract_text_from_content(content);
                        title = clean_session_title(&txt);
                    }
                }
            }
            Some("assistant") => {
                msg_count += 1;
            }
            _ => {}
        }
    }

    let final_title = summary_title.or(title)?;
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let cwd_path = cwd.unwrap_or_else(|| PathBuf::from(parent_name));
    let is_current_project = parent_name.eq_ignore_ascii_case(project_encoded)
        || paths_match_project(&cwd_path, project_root);

    Some(SyncedPastSession {
        session_id,
        provider: AgentProviderKind::ClaudeCodeCli,
        title: final_title,
        cwd: cwd_path,
        source_path: path.to_path_buf(),
        updated_at_epoch_secs: mtime_secs,
        relative_age: format_relative_age(mtime_secs),
        approx_tokens: (file_len / 5).max(120),
        message_count: msg_count.max(1),
        is_current_project,
    })
}

fn normalize_path_for_match(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn paths_match_project(cwd: &Path, project_root: &Path) -> bool {
    let proj = normalize_path_for_match(project_root);
    let c = normalize_path_for_match(cwd);
    if proj.is_empty() || c.is_empty() {
        return false;
    }
    if c == proj {
        return true;
    }
    // Strict directory-boundary match: `d:/app/sub` matches `d:/app`, never `d:/app2`.
    c.starts_with(&format!("{proj}/"))
}

fn parse_codex_session_header(
    path: &Path,
    mtime_secs: u64,
    file_len: u64,
    project_root: &Path,
) -> Option<SyncedPastSession> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("codex-session")
        .to_string();
    let mut cwd = PathBuf::new();
    let mut title: Option<String> = None;
    let mut msg_count: usize = 0;

    for line in reader.lines().take(50).flatten() {
        let Ok(val) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let payload = val.get("payload");
        if kind == "session_meta" {
            if let Some(sid) = payload
                .and_then(|p| p.get("session_id").or_else(|| p.get("id")))
                .and_then(|v| v.as_str())
            {
                session_id = sid.to_string();
            }
            if let Some(c) = payload.and_then(|p| p.get("cwd")).and_then(|v| v.as_str()) {
                cwd = PathBuf::from(c);
            }
        } else if kind == "response_item" {
            let role = payload
                .and_then(|p| p.get("role"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if role == "user" {
                msg_count += 1;
                if title.is_none() {
                    if let Some(content) = payload.and_then(|p| p.get("content")) {
                        let txt = extract_text_from_content(content);
                        title = clean_session_title(&txt);
                    }
                }
            } else if role == "assistant" {
                msg_count += 1;
            }
        }
    }

    let final_title = title?;
    let is_current_project = paths_match_project(&cwd, project_root);

    Some(SyncedPastSession {
        session_id,
        provider: AgentProviderKind::CodexCli,
        title: final_title,
        cwd,
        source_path: path.to_path_buf(),
        updated_at_epoch_secs: mtime_secs,
        relative_age: format_relative_age(mtime_secs),
        approx_tokens: (file_len / 5).max(120),
        message_count: msg_count.max(1),
        is_current_project,
    })
}

fn collect_jsonl_files(dir: &Path, max_depth: usize, out: &mut Vec<(PathBuf, u64, u64)>) {
    if max_depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name != "subagents" {
                    collect_jsonl_files(&path, max_depth - 1, out);
                }
            } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") && meta.len() > 80 {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                out.push((path, mtime, meta.len()));
            }
        }
    }
}

/// Scans real past conversations from local Claude Code (`~/.claude/projects/**/*.jsonl`)
/// and Codex CLI (`~/.codex/sessions/**/*.jsonl`), prioritizing current project sessions first.
pub fn scan_past_sessions(project_root: &Path, limit: usize) -> Vec<SyncedPastSession> {
    let Some(home) = user_home() else {
        return Vec::new();
    };
    let project_encoded = encode_claude_project_dir(project_root);
    let mut results = Vec::new();

    // 1. Claude Code sessions (~/.claude/projects/**/*.jsonl)
    let claude_projects = home.join(".claude").join("projects");
    if claude_projects.is_dir() {
        let mut files = Vec::new();
        collect_jsonl_files(&claude_projects, 2, &mut files);
        files.sort_by(|a, b| b.1.cmp(&a.1));
        for (p, mtime, len) in files.into_iter().take(limit * 3) {
            if let Some(sess) =
                parse_claude_session_header(&p, mtime, len, project_root, &project_encoded)
            {
                results.push(sess);
                if results.len() >= limit * 2 {
                    break;
                }
            }
        }
    }

    // 2. Codex CLI sessions (~/.codex/sessions/**/*.jsonl)
    let codex_sessions = home.join(".codex").join("sessions");
    if codex_sessions.is_dir() {
        let mut files = Vec::new();
        collect_jsonl_files(&codex_sessions, 4, &mut files);
        files.sort_by(|a, b| b.1.cmp(&a.1));
        for (p, mtime, len) in files.into_iter().take(limit) {
            if let Some(sess) = parse_codex_session_header(&p, mtime, len, project_root) {
                results.push(sess);
            }
        }
    }

    // 3. Google Antigravity past sessions (~/.gemini/antigravity/brain/*/.system_generated/logs/transcript.jsonl)
    let agy_brain = home.join(".gemini").join("antigravity").join("brain");
    if agy_brain.is_dir() {
        if let Ok(rd) = fs::read_dir(&agy_brain) {
            let mut brain_files: Vec<(PathBuf, u64, u64, String)> = Vec::new();
            for entry in rd.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let conv_id = entry.file_name().to_string_lossy().into_owned();
                let transcript = dir
                    .join(".system_generated")
                    .join("logs")
                    .join("transcript.jsonl");
                if let Ok(meta) = fs::metadata(&transcript) {
                    if meta.is_file() && meta.len() > 80 {
                        let mtime = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        brain_files.push((transcript, mtime, meta.len(), conv_id));
                    }
                }
            }
            brain_files.sort_by(|a, b| b.1.cmp(&a.1));
            for (path, mtime, len, conv_id) in brain_files.into_iter().take(limit / 2 + 4) {
                let short_id: String = conv_id.chars().take(8).collect();
                let mut title = format!("Antigravity {short_id}");
                if let Ok(f) = File::open(&path) {
                    for line in BufReader::new(f).lines().take(20).flatten() {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            let role = v.get("role").or_else(|| v.get("type")).and_then(|s| s.as_str()).unwrap_or("");
                            if role == "user" {
                                let txt = v
                                    .get("content")
                                    .or_else(|| v.get("text"))
                                    .map(extract_text_from_content)
                                    .unwrap_or_default();
                                if let Some(clean) = clean_session_title(&txt) {
                                    title = clean;
                                    break;
                                }
                            }
                        }
                    }
                }
                results.push(SyncedPastSession {
                    session_id: conv_id,
                    provider: AgentProviderKind::AntigravityCli,
                    title,
                    cwd: project_root.to_path_buf(),
                    source_path: path,
                    updated_at_epoch_secs: mtime,
                    relative_age: format_relative_age(mtime),
                    approx_tokens: (len / 6).max(200),
                    message_count: 2,
                    is_current_project: false,
                });
            }
        }
    }

    // 4 & 5. Oh My Pi (OMP) + Pi Coding Agent past sessions
    scan_pi_style_sessions(
        &home.join(".omp").join("agent").join("sessions"),
        AgentProviderKind::OmpCli,
        "OMP",
        project_root,
        limit,
        &mut results,
    );
    scan_pi_style_sessions(
        &home.join(".pi").join("agent").join("sessions"),
        AgentProviderKind::PiCli,
        "Pi",
        project_root,
        limit,
        &mut results,
    );

    // 6. DSH TUI sessions (~/.dsh-tui/session-lists/*.json)
    scan_dsh_tui_sessions(&home, project_root, limit, &mut results);

    // 7. Gemini CLI sessions (~/.gemini/tmp/*/chats/*.json)
    scan_gemini_cli_sessions(&home, project_root, limit, &mut results);

    // 8. OpenCode sessions (~/.local/share/opencode/storage/session/**/*.json)
    scan_opencode_sessions(&home, project_root, limit, &mut results);

    // Sort: current project sessions first (newest first), then global newest first
    results.sort_by(|a, b| {
        b.is_current_project
            .cmp(&a.is_current_project)
            .then_with(|| b.updated_at_epoch_secs.cmp(&a.updated_at_epoch_secs))
    });
    results.truncate(limit);
    results
}

fn scan_pi_style_sessions(
    sessions_dir: &Path,
    provider: AgentProviderKind,
    fallback_prefix: &str,
    project_root: &Path,
    limit: usize,
    results: &mut Vec<SyncedPastSession>,
) {
    if !sessions_dir.is_dir() {
        return;
    }
    let mut files = Vec::new();
    collect_jsonl_files(sessions_dir, 3, &mut files);
    files.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, mtime, len) in files.into_iter().take(limit) {
        let Ok(f) = File::open(&p) else {
            continue;
        };
        let mut sid = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let mut cwd = project_root.to_path_buf();
        let mut title: Option<String> = None;
        let mut msg_count: usize = 0;
        for line in BufReader::new(f).lines().take(50).flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match v.get("type").and_then(|t| t.as_str()).unwrap_or("") {
                "session" => {
                    if let Some(id) = v.get("id").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                        sid = id.to_string();
                    }
                    if let Some(c) = v.get("cwd").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                        cwd = PathBuf::from(c);
                    }
                }
                "title" => {
                    if title.is_none() {
                        if let Some(t) = v.get("title").and_then(|x| x.as_str()).and_then(clean_session_title) {
                            title = Some(t);
                        }
                    }
                }
                "message" => {
                    if let Some(msg) = v.get("message") {
                        let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("");
                        if matches!(role, "user" | "assistant") {
                            msg_count += 1;
                        }
                        if role == "user" && title.is_none() {
                            if let Some(c) = msg.get("content") {
                                let txt = extract_text_from_content(c);
                                if let Some(clean) = clean_session_title(&txt) {
                                    title = Some(clean);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if msg_count == 0 {
            continue;
        }
        let is_cur = paths_match_project(&cwd, project_root);
        results.push(SyncedPastSession {
            session_id: sid.clone(),
            provider: provider.clone(),
            title: title.unwrap_or_else(|| {
                let short_id: String = sid.chars().take(8).collect();
                format!("{fallback_prefix} {short_id}")
            }),
            cwd,
            source_path: p,
            updated_at_epoch_secs: mtime,
            relative_age: format_relative_age(mtime),
            approx_tokens: (len / 5).max(150),
            message_count: msg_count,
            is_current_project: is_cur,
        });
    }
}

fn scan_dsh_tui_sessions(
    home: &Path,
    project_root: &Path,
    limit: usize,
    results: &mut Vec<SyncedPastSession>,
) {
    let lists_dir = home.join(".dsh-tui").join("session-lists");
    if !lists_dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(&lists_dir) else {
        return;
    };
    let mut seen = std::collections::HashSet::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(rows) = val.get("rows").and_then(|r| r.as_array()) else {
            continue;
        };
        for row in rows.iter().take(limit) {
            let sid = row.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            if sid.is_empty() || !seen.insert(sid.to_string()) {
                continue;
            }
            let backend = row.get("backendId").and_then(|v| v.as_str()).unwrap_or("dsh");
            let raw_title = row
                .get("title")
                .and_then(|t| t.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or(sid);
            let title_clean = clean_session_title(raw_title)
                .unwrap_or_else(|| format!("DSH {}", sid.chars().take(8).collect::<String>()));
            let title = if backend != "dsh" {
                format!("[{backend}] {title_clean}")
            } else {
                title_clean
            };
            let cwd_str = row.get("cwd").and_then(|v| v.as_str()).unwrap_or("");
            let cwd = if cwd_str.is_empty() {
                project_root.to_path_buf()
            } else {
                PathBuf::from(cwd_str)
            };
            let updated_ms = row.get("updatedAt").and_then(|v| v.as_u64()).unwrap_or(0);
            let updated_secs = if updated_ms > 10_000_000_000 {
                updated_ms / 1000
            } else {
                updated_ms
            };
            let bytes = row.get("bytes").and_then(|v| v.as_u64()).unwrap_or(1024);
            let is_cur = paths_match_project(&cwd, project_root);
            results.push(SyncedPastSession {
                session_id: sid.to_string(),
                provider: AgentProviderKind::DshTuiCli,
                title,
                cwd,
                source_path: path.clone(),
                updated_at_epoch_secs: updated_secs,
                relative_age: format_relative_age(updated_secs),
                approx_tokens: (bytes / 5).max(160),
                message_count: 2,
                is_current_project: is_cur,
            });
        }
    }
}

fn scan_gemini_cli_sessions(
    home: &Path,
    project_root: &Path,
    limit: usize,
    results: &mut Vec<SyncedPastSession>,
) {
    let tmp_dir = home.join(".gemini").join("tmp");
    if !tmp_dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(&tmp_dir) else {
        return;
    };
    let mut chat_files = Vec::new();
    for entry in rd.flatten() {
        let chats_dir = entry.path().join("chats");
        if !chats_dir.is_dir() {
            continue;
        }
        if let Ok(crd) = fs::read_dir(&chats_dir) {
            for ce in crd.flatten() {
                let p = ce.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(meta) = ce.metadata() {
                        if meta.is_file() && meta.len() > 40 {
                            let mtime = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            chat_files.push((p, mtime, meta.len()));
                        }
                    }
                }
            }
        }
    }
    chat_files.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, mtime, len) in chat_files.into_iter().take(limit) {
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let sid = val
            .get("sessionId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("gemini")
                    .to_string()
            });
        let Some(msgs) = val.get("messages").and_then(|m| m.as_array()) else {
            continue;
        };
        if msgs.is_empty() {
            continue;
        }
        let mut title = None;
        for m in msgs {
            let t = m.get("type").or_else(|| m.get("role")).and_then(|v| v.as_str()).unwrap_or("");
            if t == "user" {
                let txt = m.get("content").map(extract_text_from_content).unwrap_or_default();
                if let Some(c) = clean_session_title(&txt) {
                    title = Some(c);
                    break;
                }
            }
        }
        let Some(final_title) = title else {
            continue;
        };
        results.push(SyncedPastSession {
            session_id: sid,
            provider: AgentProviderKind::GeminiCli,
            title: final_title,
            cwd: project_root.to_path_buf(),
            source_path: p,
            updated_at_epoch_secs: mtime,
            relative_age: format_relative_age(mtime),
            approx_tokens: (len / 5).max(150),
            message_count: msgs.len(),
            is_current_project: false,
        });
    }
}

fn scan_opencode_sessions(
    home: &Path,
    project_root: &Path,
    limit: usize,
    results: &mut Vec<SyncedPastSession>,
) {
    let sess_dir = home
        .join(".local")
        .join("share")
        .join("opencode")
        .join("storage")
        .join("session");
    if !sess_dir.is_dir() {
        return;
    }
    let mut stack = vec![sess_dir];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    stack.push(p);
                } else if p.extension().and_then(|e| e.to_str()) == Some("json") && meta.len() > 20 {
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    files.push((p, mtime, meta.len()));
                }
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, mtime, len) in files.into_iter().take(limit) {
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let sid = val.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if sid.is_empty() {
            continue;
        }
        let raw_title = val.get("title").and_then(|v| v.as_str()).unwrap_or(sid);
        let title = clean_session_title(raw_title)
            .unwrap_or_else(|| format!("OpenCode {}", sid.chars().take(8).collect::<String>()));
        let cwd = val
            .get("directory")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| project_root.to_path_buf());
        let is_cur = paths_match_project(&cwd, project_root);
        results.push(SyncedPastSession {
            session_id: sid.to_string(),
            provider: AgentProviderKind::OpenCodeCli,
            title,
            cwd,
            source_path: p,
            updated_at_epoch_secs: mtime,
            relative_age: format_relative_age(mtime),
            approx_tokens: (len / 5).max(150),
            message_count: 2,
            is_current_project: is_cur,
        });
    }
}

/// Hydrates full conversation turns and token count from a synced session file on disk.
pub fn load_past_session_transcript(session: &SyncedPastSession) -> (Vec<SyncedReplayTurn>, u64) {
    if session.provider == AgentProviderKind::GeminiCli {
        if let Ok(raw) = fs::read_to_string(&session.source_path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(msgs) = val.get("messages").and_then(|m| m.as_array()) {
                    let mut turns = Vec::new();
                    for m in msgs {
                        let role = m.get("type").or_else(|| m.get("role")).and_then(|v| v.as_str()).unwrap_or("");
                        let txt = m.get("content").map(extract_text_from_content).unwrap_or_default();
                        if !txt.trim().is_empty() {
                            if role == "user" {
                                turns.push(SyncedReplayTurn::User(txt));
                            } else if role == "gemini" || role == "model" || role == "assistant" {
                                turns.push(SyncedReplayTurn::Assistant(txt));
                            }
                        }
                    }
                    return (turns, session.approx_tokens);
                }
            }
        }
        return (Vec::new(), session.approx_tokens);
    }
    if session.provider == AgentProviderKind::DshTuiCli {
        if let Some(home) = user_home() {
            // If DSH TUI session ran under Claude or Codex kernel, reuse its full JSONL transcript!
            let claude_dir = home.join(".claude").join("projects");
            let mut candidates = Vec::new();
            collect_jsonl_files(&claude_dir, 2, &mut candidates);
            if let Some((p, _, _)) = candidates.into_iter().find(|(p, _, _)| {
                p.file_stem().and_then(|s| s.to_str()) == Some(session.session_id.as_str())
            }) {
                let mut proxy = session.clone();
                proxy.provider = AgentProviderKind::ClaudeCodeCli;
                proxy.source_path = p;
                return load_past_session_transcript(&proxy);
            }
        }
        return (
            vec![SyncedReplayTurn::Assistant(format!(
                "Resumable **DSH TUI** session `{}` (cwd: `{}`). Send your next prompt to continue this session.",
                session.session_id,
                session.cwd.display()
            ))],
            session.approx_tokens,
        );
    }
    let Ok(file) = File::open(&session.source_path) else {
        return (Vec::new(), session.approx_tokens);
    };
    let reader = BufReader::new(file);
    let mut turns = Vec::new();
    let mut tokens: u64 = 0;

    for line in reader.lines().take(20_000).map_while(Result::ok) {
        let Ok(val) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match session.provider {
            AgentProviderKind::ClaudeCodeCli => {
                let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "user" {
                    if let Some(content) = val.get("message").and_then(|m| m.get("content")) {
                        let txt = extract_text_from_content(content);
                        if clean_session_title(&txt).is_some() {
                            turns.push(SyncedReplayTurn::User(txt));
                        }
                    }
                } else if kind == "assistant" {
                    if let Some(usage) = val.get("message").and_then(|m| m.get("usage")) {
                        tokens += usage.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        tokens += usage.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        tokens += usage
                            .get("cache_read_input_tokens")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                    }
                    if let Some(content) = val.get("message").and_then(|m| m.get("content")) {
                        if let Some(arr) = content.as_array() {
                            for block in arr {
                                match block.get("type").and_then(|v| v.as_str()) {
                                    Some("text") => {
                                        if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                                            if !t.trim().is_empty() {
                                                turns.push(SyncedReplayTurn::Assistant(t.trim().to_string()));
                                            }
                                        }
                                    }
                                    Some("tool_use") => {
                                        let name = block
                                            .get("name")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("tool")
                                            .to_string();
                                        let summary = block
                                            .get("input")
                                            .map(|v| v.to_string())
                                            .unwrap_or_default()
                                            .chars()
                                            .take(140)
                                            .collect();
                                        turns.push(SyncedReplayTurn::Tool { name, summary });
                                    }
                                    _ => {}
                                }
                            }
                        } else {
                            let txt = extract_text_from_content(content);
                            if !txt.trim().is_empty() {
                                turns.push(SyncedReplayTurn::Assistant(txt));
                            }
                        }
                    }
                }
            }
            AgentProviderKind::CodexCli => {
                if val.get("type").and_then(|v| v.as_str()) == Some("response_item") {
                    if let Some(payload) = val.get("payload") {
                        let role = payload.get("role").and_then(|v| v.as_str()).unwrap_or("");
                        if let Some(content) = payload.get("content") {
                            let txt = extract_text_from_content(content);
                            if !txt.trim().is_empty() {
                                if role == "user" {
                                    turns.push(SyncedReplayTurn::User(txt));
                                } else if role == "assistant" {
                                    turns.push(SyncedReplayTurn::Assistant(txt));
                                }
                            }
                        }
                    }
                }
            }
            AgentProviderKind::AntigravityCli => {
                let role = val
                    .get("role")
                    .or_else(|| val.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let txt = val
                    .get("content")
                    .or_else(|| val.get("text"))
                    .map(extract_text_from_content)
                    .unwrap_or_default();
                if !txt.trim().is_empty() {
                    if role == "user" {
                        if clean_session_title(&txt).is_some() {
                            turns.push(SyncedReplayTurn::User(txt));
                        }
                    } else if role == "model" || role == "assistant" {
                        turns.push(SyncedReplayTurn::Assistant(txt));
                    }
                }
            }
            AgentProviderKind::OmpCli | AgentProviderKind::PiCli => {
                if val.get("type").and_then(|v| v.as_str()) == Some("message") {
                    if let Some(msg) = val.get("message") {
                        let role = msg.get("role").and_then(|v| v.as_str()).unwrap_or("");
                        if let Some(usage) = msg.get("usage") {
                            tokens += usage.get("input").and_then(|v| v.as_u64()).unwrap_or(0);
                            tokens += usage.get("output").and_then(|v| v.as_u64()).unwrap_or(0);
                            tokens += usage.get("cacheRead").and_then(|v| v.as_u64()).unwrap_or(0);
                        }
                        if let Some(content) = msg.get("content") {
                            if role == "user" {
                                let txt = extract_text_from_content(content);
                                if clean_session_title(&txt).is_some() {
                                    turns.push(SyncedReplayTurn::User(txt));
                                }
                            } else if role == "assistant" {
                                if let Some(arr) = content.as_array() {
                                    for block in arr {
                                        match block.get("type").and_then(|v| v.as_str()) {
                                            Some("text") => {
                                                if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                                                    if !t.trim().is_empty() {
                                                        turns.push(SyncedReplayTurn::Assistant(t.to_string()));
                                                    }
                                                }
                                            }
                                            Some("toolCall") | Some("tool_use") => {
                                                let name = block
                                                    .get("name")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("tool")
                                                    .to_string();
                                                let summary = block
                                                    .get("arguments")
                                                    .or_else(|| block.get("input"))
                                                    .map(|v| v.to_string())
                                                    .unwrap_or_default()
                                                    .chars()
                                                    .take(140)
                                                    .collect();
                                                turns.push(SyncedReplayTurn::Tool { name, summary });
                                            }
                                            _ => {}
                                        }
                                    }
                                } else {
                                    let txt = extract_text_from_content(content);
                                    if !txt.trim().is_empty() {
                                        turns.push(SyncedReplayTurn::Assistant(txt));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if turns.len() > 80 {
        let start = turns.len() - 80;
        turns = turns.split_off(start);
    }
    (turns, tokens.max(session.approx_tokens))
}

/// Safely deletes a synced local session file (restricted to supported CLI session directories).
pub fn delete_past_session_file(path: &Path) -> anyhow::Result<()> {
    let Some(home) = user_home() else {
        anyhow::bail!("Home directory unavailable");
    };
    let allowed_roots = [
        home.join(".claude").join("projects"),
        home.join(".codex").join("sessions"),
        home.join(".gemini").join("antigravity").join("brain"),
        home.join(".gemini").join("tmp"),
        home.join(".omp").join("agent").join("sessions"),
        home.join(".pi").join("agent").join("sessions"),
        home.join(".dsh-tui").join("session-lists"),
        home.join(".local").join("share").join("opencode").join("storage").join("session"),
    ];
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let allowed = allowed_roots.iter().any(|r| {
        let rc = fs::canonicalize(r).unwrap_or_else(|_| r.clone());
        canon.starts_with(&rc)
    });
    if !allowed {
        anyhow::bail!("Refusing to delete path outside CLI session directories");
    }
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredMcpServer {
    pub name: String,
    pub source: String, // "Claude Code" | "Codex CLI" | "Workspace"
    pub transport_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredGlobalSkill {
    pub name: String,
    pub description: String,
    pub source_agent: String,
    pub display_path: String,
    #[serde(default)]
    pub full_path: PathBuf,
}

pub fn agent_key_for_provider(provider: &AgentProviderKind) -> &'static str {
    match provider {
        AgentProviderKind::ClaudeCodeCli => "claude",
        AgentProviderKind::AntigravityCli => "agy",
        AgentProviderKind::CodexCli => "codex",
        AgentProviderKind::OpenCodeCli => "opencode",
        AgentProviderKind::GitHubCopilotCli => "gh",
        AgentProviderKind::HermesCli => "hermes",
        AgentProviderKind::OmpCli => "omp",
        AgentProviderKind::PiCli => "pi",
        AgentProviderKind::GeminiCli => "gemini",
        AgentProviderKind::QwenCodeCli => "qwen",
        AgentProviderKind::KimiCli => "kimi",
        AgentProviderKind::GrokCli => "grok",
        AgentProviderKind::GooseCli => "goose",
        AgentProviderKind::AiderCli => "aider",
        AgentProviderKind::CursorAgentCli => "cursor-agent",
        AgentProviderKind::DshTuiCli => "dsh-tui",
        AgentProviderKind::NativeOllamaLocal => "ollama",
        AgentProviderKind::NativeAnthropic => "anthropic",
        AgentProviderKind::NativeOpenAi => "openai",
        AgentProviderKind::NativeDeepSeek => "deepseek",
        _ => "custom",
    }
}

/// Live model discovery for any BYOK / custom provider endpoint (`OpenAI Chat Completions`,
/// `OpenAI Responses API`, `Anthropic Messages`, `Google Gemini`, or `Ollama`).
/// Uses native `curl.exe` / `curl` with strict timeouts so there is zero heavy TLS crate bloat.
pub fn fetch_provider_models(
    base_url: &str,
    api_key: &str,
    api_format: &str,
) -> Result<Vec<String>, String> {
    fetch_provider_models_with_context(base_url, api_key, api_format).map(|models| models.ids)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderModels {
    pub ids: Vec<String>,
    pub context_windows: std::collections::BTreeMap<String, u64>,
}

pub fn fetch_provider_models_with_context(
    base_url: &str,
    api_key: &str,
    api_format: &str,
) -> Result<ProviderModels, String> {
    let raw_base = base_url.trim().trim_end_matches('/');
    if raw_base.is_empty() {
        return Err("Base URL is empty".to_string());
    }
    let key = api_key.trim();
    let is_ollama = raw_base.contains("11434") || raw_base.contains("ollama");
    let is_anthropic = api_format.to_ascii_lowercase().contains("anthropic");
    let is_gemini = api_format.to_ascii_lowercase().contains("gemini")
        || raw_base.contains("generativelanguage.googleapis.com");

    // Strip trailing endpoint suffixes if user pasted full chat URL
    let clean_base = raw_base
        .trim_end_matches("/chat/completions")
        .trim_end_matches("/responses")
        .trim_end_matches("/messages")
        .trim_end_matches('/');

    let mut urls: Vec<String> = Vec::new();
    if is_ollama {
        let origin = clean_base.trim_end_matches("/v1");
        urls.push(format!("{origin}/api/tags"));
        urls.push(format!("{origin}/v1/models"));
    } else if is_gemini {
        let sep = if clean_base.ends_with("/models") { "" } else { "/models" };
        urls.push(format!("{clean_base}{sep}"));
    } else if clean_base.ends_with("/models") {
        urls.push(clean_base.to_string());
    } else if clean_base.ends_with("/v1")
        || clean_base.ends_with("/v1beta")
        || clean_base.ends_with("/v1alpha")
        || clean_base.ends_with("/v4")
        || clean_base.ends_with("/v3")
        || clean_base.ends_with("/v2")
        || clean_base.ends_with("/api/v1")
        || clean_base.ends_with("/compatible-mode/v1")
    {
        urls.push(format!("{clean_base}/models"));
    } else if is_anthropic {
        urls.push(format!("{clean_base}/v1/models"));
        urls.push(format!("{clean_base}/models"));
    } else {
        urls.push(format!("{clean_base}/models"));
        urls.push(format!("{clean_base}/v1/models"));
    }

    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut last_err = String::from("No models endpoint responded");

    for url in urls {
        let mut cfg_lines = String::from("header = \"Accept: application/json\"\n");
        let safe_key = key.replace(['\r', '\n', '"', '\\'], "");
        if !safe_key.is_empty() {
            if is_anthropic {
                cfg_lines.push_str(&format!("header = \"x-api-key: {safe_key}\"\n"));
                cfg_lines.push_str("header = \"anthropic-version: 2023-06-01\"\n");
                cfg_lines.push_str(&format!("header = \"Authorization: Bearer {safe_key}\"\n"));
            } else if is_gemini {
                cfg_lines.push_str(&format!("header = \"x-goog-api-key: {safe_key}\"\n"));
            } else {
                cfg_lines.push_str(&format!("header = \"Authorization: Bearer {safe_key}\"\n"));
            }
        }
        if url.contains("openrouter.ai") {
            cfg_lines.push_str("header = \"HTTP-Referer: https://nakroth.local\"\n");
        }
        let mut cmd = std::process::Command::new(curl_bin);
        cmd.args(["-sS", "--max-time", "12", "-K", "-", &url])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let spawn_out = cmd.spawn().and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(cfg_lines.as_bytes());
            }
            child.wait_with_output()
        });

        match spawn_out {
            Ok(out) => {
                let body = String::from_utf8_lossy(&out.stdout).to_string();
                let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !out.status.success() && body.trim().is_empty() {
                    last_err = if err_txt.is_empty() {
                        format!("HTTP request failed ({url})")
                    } else {
                        err_txt
                    };
                    continue;
                }
                let parsed = parse_models_with_context(&body);
                match parsed {
                    Ok(models) if !models.ids.is_empty() => return Ok(models),
                    Ok(_) => {
                        last_err = format!("Endpoint returned 0 models ({url})");
                    }
                    Err(e) => {
                        last_err = e;
                    }
                }
            }
            Err(e) => {
                last_err = format!("curl failed: {e}");
            }
        }
    }
    Err(last_err)
}

pub fn parse_models_json_payload(body: &str) -> Result<Vec<String>, String> {
    parse_models_with_context(body).map(|models| models.ids)
}

pub fn parse_models_with_context(body: &str) -> Result<ProviderModels, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("Empty response body".to_string());
    }
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Invalid JSON response: {e}"))?;

    if let Some(err_obj) = val.get("error") {
        let msg = err_obj
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| err_obj.as_str())
            .unwrap_or("API returned an error");
        return Err(msg.chars().take(140).collect());
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut models: Vec<String> = Vec::new();
    let mut context_windows = std::collections::BTreeMap::new();
    let mut push_item = |item: &Value, raw: &str| {
        let cleaned = raw.trim().trim_start_matches("models/").to_string();
        if cleaned.is_empty() { return; }
        if seen.insert(cleaned.clone()) { models.push(cleaned.clone()); }
        let window = ["context_length", "context_window", "contextWindow", "inputTokenLimit"]
            .iter()
            .find_map(|key| item.get(*key).and_then(Value::as_u64).filter(|value| *value > 0));
        if let Some(window) = window { context_windows.insert(cleaned, window); }
    };

    // OpenAI / Anthropic / OpenRouter / DeepSeek / Z.ai / Qwen / Kimi / MiniMax: { "data": [ { "id": "..." } ] }
    if let Some(arr) = val.get("data").and_then(Value::as_array) {
        for item in arr {
            if let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
            {
                push_item(item, id);
            } else if let Some(s) = item.as_str() {
                push_item(item, s);
            }
        }
    }
    // Ollama / Google Gemini: { "models": [ { "name": "..." } | { "id": "..." } ] }
    if let Some(arr) = val.get("models").and_then(Value::as_array) {
        for item in arr {
            if let Some(id) = item
                .get("name")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("model"))
                .and_then(Value::as_str)
            {
                push_item(item, id);
            } else if let Some(s) = item.as_str() {
                push_item(item, s);
            }
        }
    }
    // Raw array of model objects/strings
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
            {
                push_item(item, id);
            } else if let Some(s) = item.as_str() {
                push_item(item, s);
            }
        }
    }

    models.sort();
    Ok(ProviderModels { ids: models, context_windows })
}

fn push_mcp_from_json_map(
    map: &serde_json::Map<String, Value>,
    source: &str,
    out: &mut Vec<DiscoveredMcpServer>,
    seen: &mut HashSet<String>,
) {
    for (name, cfg) in map {
        let key = format!("{}:{}", source, name.to_ascii_lowercase());
        if !seen.insert(key) {
            continue;
        }
        let summary = if let Some(url) = cfg
            .get("url")
            .or_else(|| cfg.get("serverUrl"))
            .and_then(Value::as_str)
        {
            format!("http: {url}")
        } else if let Some(cmd_arr) = cfg.get("command").and_then(Value::as_array) {
            let parts: Vec<&str> = cmd_arr.iter().filter_map(Value::as_str).collect();
            if parts.is_empty() {
                "stdio: mcp".to_string()
            } else {
                format!("stdio: {}", parts.join(" "))
            }
        } else {
            let cmd = cfg.get("command").and_then(Value::as_str).unwrap_or("mcp");
            let args: Vec<&str> = cfg
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if args.is_empty() {
                format!("stdio: {cmd}")
            } else {
                format!("stdio: {cmd} {}", args.join(" "))
            }
        };
        out.push(DiscoveredMcpServer {
            name: name.clone(),
            source: source.to_string(),
            transport_summary: summary,
        });
    }
}

fn codex_mcp_config(cwd: &Path) -> Option<String> {
    let dir = match std::env::var_os("CODEX_HOME").filter(|s| !s.is_empty()) {
        Some(path) => cwd.join(path),
        None => user_home()?.join(".codex"),
    };
    fs::read_to_string(dir.join("config.toml")).ok()
}

fn codex_mcp_servers(config: &str) -> toml::Table {
    config.parse::<toml::Table>().ok()
        .and_then(|mut root| root.remove("mcp_servers"))
        .and_then(|servers| match servers { toml::Value::Table(table) => Some(table), _ => None })
        .unwrap_or_default()
}

// An enabled=false override for a foreign server creates a transport-less Codex entry.
fn codex_mcp_overrides(config: &str, disabled: &[String]) -> Vec<String> {
    let servers = codex_mcp_servers(config);
    let mut args = Vec::new();
    for (name, server) in servers {
        if !disabled.contains(&name) || name.is_empty()
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) {
            continue;
        }
        if ["command", "url"].iter().any(|key| {
            server.get(*key).and_then(toml::Value::as_str).is_some_and(|v| !v.trim().is_empty())
        }) {
            args.push("-c".into());
            args.push(format!("mcp_servers.{name}.enabled=false"));
        }
    }
    args
}

pub fn codex_disabled_mcp_args(cwd: &Path, disabled: &[String]) -> Vec<String> {
    if disabled.is_empty() {
        return Vec::new();
    }
    codex_mcp_config(cwd).map(|config| codex_mcp_overrides(&config, disabled)).unwrap_or_default()
}

/// Scans real MCP servers configured across ALL local AI tools & workspace configs:
/// 1. Claude Code (`~/.claude.json`, `~/.claude/settings.json`)
/// 2. Codex CLI (`~/.codex/config.toml`)
/// 3. Antigravity (`~/.gemini/antigravity/mcp_config.json`, `~/.gemini/settings.json`)
/// 4. OpenCode (`~/.config/opencode/opencode.json[c]`)
/// 5. OMP (`~/.omp/agent/mcp.json`, `~/.omp/agent/config.yml`)
/// 6. Cursor (`~/.cursor/mcp.json`)
/// 7. Hermes (`~/.hermes/mcp.json`, `~/.hermes/config.yaml`)
/// 8. Workspace (`<project_root>/.mcp.json`)
pub fn scan_discovered_mcp_servers(project_root: &Path) -> Vec<DiscoveredMcpServer> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Some(home) = user_home() {
        // 1. Claude Code (~/.claude.json + ~/.claude/settings.json)
        for p in [
            home.join(".claude.json"),
            home.join(".claude").join("settings.json"),
        ] {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    if let Some(map) = val.get("mcpServers").and_then(Value::as_object) {
                        push_mcp_from_json_map(map, "Claude Code", &mut out, &mut seen);
                    }
                }
            }
        }

        // 2. Codex CLI (~/.codex/config.toml -> [mcp_servers.<name>])
        if let Some(raw) = codex_mcp_config(project_root) {
            for (name, server) in codex_mcp_servers(&raw) {
                if !seen.insert(format!("Codex CLI:{}", name.to_ascii_lowercase())) { continue; }
                let transport_summary = if server.get("url").and_then(toml::Value::as_str).is_some() {
                    "HTTP".to_owned()
                } else if let Some(cmd) = server.get("command").and_then(toml::Value::as_str) {
                    format!("stdio: {cmd}")
                } else {
                    "Missing command or URL".to_owned()
                };
                out.push(DiscoveredMcpServer { name, source: "Codex CLI".into(), transport_summary });
            }
        }

        // 3. Antigravity (`~/.gemini/antigravity/mcp_config.json` & `~/.gemini/settings.json`)
        for p in [
            home.join(".gemini").join("antigravity").join("mcp_config.json"),
            home.join(".gemini").join("settings.json"),
        ] {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                    if let Some(map) = val.get("mcpServers").and_then(Value::as_object) {
                        push_mcp_from_json_map(map, "Antigravity", &mut out, &mut seen);
                    }
                }
            }
        }

        // 4. OpenCode (`~/.config/opencode/opencode.json` & `.jsonc`)
        for fname in ["opencode.json", "opencode.jsonc"] {
            let p = home.join(".config").join("opencode").join(fname);
            if let Ok(raw) = fs::read_to_string(&p) {
                let cleaned = strip_jsonc_line_comments(&raw);
                if let Ok(val) = serde_json::from_str::<Value>(&cleaned) {
                    for key in ["mcp", "mcpServers"] {
                        if let Some(map) = val.get(key).and_then(Value::as_object) {
                            push_mcp_from_json_map(map, "OpenCode", &mut out, &mut seen);
                        }
                    }
                }
            }
        }

        // 5. OMP (`~/.omp/agent/mcp.json` & `~/.omp/agent/config.yml`)
        if let Ok(raw) = fs::read_to_string(home.join(".omp").join("agent").join("mcp.json")) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(map) = val
                    .get("mcpServers")
                    .or_else(|| val.get("servers"))
                    .and_then(Value::as_object)
                {
                    push_mcp_from_json_map(map, "OMP", &mut out, &mut seen);
                }
            }
        }
        if let Ok(raw) = fs::read_to_string(home.join(".omp").join("agent").join("config.yml")) {
            if let Ok(val) = serde_yaml::from_str::<Value>(&raw) {
                if let Some(map) = val
                    .get("mcpServers")
                    .or_else(|| val.get("mcp"))
                    .and_then(Value::as_object)
                {
                    push_mcp_from_json_map(map, "OMP", &mut out, &mut seen);
                }
            }
        }

        // 6. Cursor (`~/.cursor/mcp.json`)
        if let Ok(raw) = fs::read_to_string(home.join(".cursor").join("mcp.json")) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(map) = val.get("mcpServers").and_then(Value::as_object) {
                    push_mcp_from_json_map(map, "Cursor", &mut out, &mut seen);
                }
            }
        }

        // 7. Hermes (`~/.hermes/mcp.json` & `~/.hermes/config.yaml`)
        if let Ok(raw) = fs::read_to_string(home.join(".hermes").join("mcp.json")) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(map) = val.get("mcpServers").and_then(Value::as_object) {
                    push_mcp_from_json_map(map, "Hermes", &mut out, &mut seen);
                }
            }
        }
        if let Ok(raw) = fs::read_to_string(home.join(".hermes").join("config.yaml")) {
            if let Ok(val) = serde_yaml::from_str::<Value>(&raw) {
                if let Some(map) = val
                    .get("mcp_servers")
                    .or_else(|| val.get("mcpServers"))
                    .and_then(Value::as_object)
                {
                    push_mcp_from_json_map(map, "Hermes", &mut out, &mut seen);
                }
            }
        }
    }

    // 8. Workspace .mcp.json
    if let Ok(raw) = fs::read_to_string(project_root.join(".mcp.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(map) = val.get("mcpServers").and_then(Value::as_object) {
                push_mcp_from_json_map(map, "Workspace", &mut out, &mut seen);
            }
        }
    }

    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Adds or updates a stdio/HTTP MCP server entry inside `<project_root>/.mcp.json`.
pub fn add_workspace_mcp_server(
    project_root: &Path,
    name: &str,
    command_or_url: &str,
    args: &[String],
) -> Result<PathBuf, String> {
    let clean_name = name.trim();
    let clean_target = command_or_url.trim();
    if clean_name.is_empty() || clean_target.is_empty() {
        return Err("Server name and command/URL are required".to_string());
    }
    let path = project_root.join(".mcp.json");
    let mut root: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({ "mcpServers": {} }));
    if !root.is_object() {
        root = serde_json::json!({ "mcpServers": {} });
    }
    let servers = root
        .as_object_mut()
        .unwrap()
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !servers.is_object() {
        *servers = serde_json::json!({});
    }
    let entry = if clean_target.starts_with("http://") || clean_target.starts_with("https://") {
        serde_json::json!({ "url": clean_target })
    } else {
        serde_json::json!({
            "command": clean_target,
            "args": args,
        })
    };
    servers
        .as_object_mut()
        .unwrap()
        .insert(clean_name.to_string(), entry);
    let formatted = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(&path, formatted).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Scans real `SKILL.md` & command `.md` files across universal `~/.agents/skills`,
/// `~/.claude/skills`, `~/.claude/commands`, `~/.claude/plugins/**/skills`, `~/.codex/skills`,
/// `~/.config/opencode/skills`, `~/.cursor/skills`, `~/.copilot/skills`,
/// `~/.gemini/config/skills`, `~/.gemini/config/plugins/**/skills`, `~/.hermes/skills`,
/// `~/.omp/agent/skills`, and project-local `.agents/skills`, `.claude/skills`,
/// `.claude/commands`, `.opencode/skills`, `.cursor/skills`, `.github/skills`, `.nakroth/skills`.
/// Supports symlinks and up to 2 levels of nested `<category>/<skill>/SKILL.md` folders.
/// Returns `(skills_preview, total_count)`.
pub fn scan_global_agent_skills(project_root: &Path, preview_limit: usize) -> (Vec<DiscoveredGlobalSkill>, usize) {
    let mut skill_roots: Vec<(PathBuf, &str, &str)> = Vec::new();
    let mut cmd_roots: Vec<(PathBuf, &str, &str)> = Vec::new();
    let mut plugin_roots: Vec<(PathBuf, &str, &str)> = Vec::new();
    if let Some(home) = user_home() {
        // Universal Agent Skills spec (`npx skills add -g` / skills.sh) — scanned first so symlinks attribute cleanly to Agents
        skill_roots.push((home.join(".agents").join("skills"), "Agents", "~/.agents/skills"));
        skill_roots.push((home.join(".claude").join("skills"), "Claude Code", "~/.claude/skills"));
        cmd_roots.push((home.join(".claude").join("commands"), "Claude Code", "~/.claude/commands"));
        plugin_roots.push((home.join(".claude").join("plugins"), "Claude Code", "~/.claude/plugins"));
        skill_roots.push((home.join(".codex").join("skills"), "Codex", "~/.codex/skills"));
        skill_roots.push((
            home.join(".config").join("opencode").join("skills"),
            "OpenCode",
            "~/.config/opencode/skills",
        ));
        skill_roots.push((home.join(".opencode").join("skills"), "OpenCode", "~/.opencode/skills"));
        skill_roots.push((home.join(".cursor").join("skills"), "Cursor", "~/.cursor/skills"));
        skill_roots.push((home.join(".copilot").join("skills"), "Copilot", "~/.copilot/skills"));
        skill_roots.push((
            home.join(".gemini").join("config").join("skills"),
            "Antigravity",
            "~/.gemini/config/skills",
        ));
        plugin_roots.push((
            home.join(".gemini").join("config").join("plugins"),
            "Antigravity",
            "~/.gemini/config/plugins",
        ));
        skill_roots.push((home.join(".hermes").join("skills"), "Hermes", "~/.hermes/skills"));
        skill_roots.push((home.join(".omp").join("agent").join("skills"), "OMP", "~/.omp/agent/skills"));
    }
    skill_roots.push((project_root.join(".agents").join("skills"), "Agents (Project)", ".agents/skills"));
    skill_roots.push((project_root.join(".claude").join("skills"), "Project", ".claude/skills"));
    cmd_roots.push((project_root.join(".claude").join("commands"), "Project", ".claude/commands"));
    skill_roots.push((project_root.join(".opencode").join("skills"), "OpenCode (Project)", ".opencode/skills"));
    skill_roots.push((project_root.join(".cursor").join("skills"), "Cursor (Project)", ".cursor/skills"));
    skill_roots.push((project_root.join(".github").join("skills"), "Copilot (Project)", ".github/skills"));
    skill_roots.push((
        project_root.join(".nakroth").join("skills"),
        "Nakroth",
        ".nakroth/skills",
    ));

    let parse_md_meta = |file_path: &Path, fallback_name: &str| -> (String, String) {
        let mut name = fallback_name.to_string();
        let mut desc = String::new();
        if let Ok(raw) = fs::read_to_string(file_path) {
            for line in raw.lines().take(28) {
                let tr = line.trim();
                if let Some(rest) = tr.strip_prefix("name:") {
                    let v = rest.trim().trim_matches('"').trim_matches('\'');
                    if !v.is_empty() {
                        name = v.to_string();
                    }
                } else if let Some(rest) = tr.strip_prefix("description:") {
                    let v = rest.trim().trim_matches('"').trim_matches('\'');
                    if !v.is_empty() {
                        desc = v.chars().take(180).collect();
                    }
                }
            }
            if desc.is_empty() {
                for line in raw.lines() {
                    let tr = line.trim();
                    if !tr.is_empty() && !tr.starts_with("---") && !tr.starts_with('#') {
                        desc = tr.chars().take(160).collect();
                        break;
                    }
                }
            }
        }
        (name, desc)
    };

    let mut all = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut total = 0usize;

    let mut push_skill = |name: String, desc: String, source: &str, display_path: String, full_path: PathBuf| {
        let canonical = fs::canonicalize(&full_path).unwrap_or_else(|_| full_path.clone());
        if !seen_paths.insert(canonical) {
            return;
        }
        let key = name.to_ascii_lowercase();
        if !seen_names.insert(key) {
            return;
        }
        total += 1;
        if all.len() >= preview_limit {
            return;
        }
        all.push(DiscoveredGlobalSkill {
            name: name.clone(),
            description: if desc.is_empty() {
                format!("Agent skill ({name})")
            } else {
                desc
            },
            source_agent: source.to_string(),
            display_path,
            full_path,
        });
    };

    for (dir, source, prefix) in skill_roots {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let sub = entry.path();
            if !sub.is_dir() {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().into_owned();
            if folder.starts_with('.') {
                continue;
            }
            let skill_md = sub.join("SKILL.md");
            if skill_md.is_file() {
                let (name, desc) = parse_md_meta(&skill_md, &folder);
                push_skill(name, desc, source, format!("{prefix}/{folder}/SKILL.md"), skill_md);
            } else if let Ok(nested_rd) = fs::read_dir(&sub) {
                // Support 2-level nested skill categories (`<root>/<category>/<skill>/SKILL.md`)
                let mut nested_entries: Vec<_> = nested_rd.flatten().collect();
                nested_entries.sort_by_key(|e| e.file_name());
                for nentry in nested_entries {
                    let nsub = nentry.path();
                    if !nsub.is_dir() {
                        continue;
                    }
                    let nfolder = nentry.file_name().to_string_lossy().into_owned();
                    if nfolder.starts_with('.') {
                        continue;
                    }
                    let nskill = nsub.join("SKILL.md");
                    if nskill.is_file() {
                        let (name, desc) = parse_md_meta(&nskill, &nfolder);
                        push_skill(
                            name,
                            desc,
                            source,
                            format!("{prefix}/{folder}/{nfolder}/SKILL.md"),
                            nskill,
                        );
                    }
                }
            }
        }
    }

    // Scan `<dir>/*.md` custom slash commands (e.g. `~/.claude/commands/*.md`)
    for (dir, source, prefix) in cmd_roots {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false) {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("cmd").to_string();
                let (name, desc) = parse_md_meta(&p, &stem);
                push_skill(name, desc, source, format!("{prefix}/{stem}.md"), p);
            }
        }
    }

    // Scan `<plugin_root>/<plugin>/skills/<skill>/SKILL.md` (1 level of plugin nesting)
    for (dir, source, prefix) in plugin_roots {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for plugin in rd.flatten() {
            let skills_dir = plugin.path().join("skills");
            if !skills_dir.is_dir() {
                continue;
            }
            let p_name = plugin.file_name().to_string_lossy().into_owned();
            let Ok(srd) = fs::read_dir(&skills_dir) else {
                continue;
            };
            for entry in srd.flatten() {
                let skill_md = entry.path().join("SKILL.md");
                if !skill_md.is_file() {
                    continue;
                }
                let folder = entry.file_name().to_string_lossy().into_owned();
                let (name, desc) = parse_md_meta(&skill_md, &folder);
                push_skill(
                    name,
                    desc,
                    source,
                    format!("{prefix}/{p_name}/skills/{folder}/SKILL.md"),
                    skill_md,
                );
            }
        }
    }

    all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (all, total)
}

// =============================================================================
// v1.1.4: Codex Cache & Custom Providers, Agy Live Cache, OAuth Login Spec,
//         Local Auth Status Detection & Agent Environment Diagnostics (Doctor)
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodexCachedModel {
    pub slug: String,
    pub display_name: String,
    pub reasoning_levels: Vec<String>,
    #[serde(default)]
    pub context_window: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodexCustomProvider {
    pub id: String,
    pub name: String,
    pub base_url: String,
}

/// Strictly parses ONLY the top-level (root section, before any `[section]`) `model = "..."`
/// from `~/.codex/config.toml` so quoted keys in `[tui.*]` or `[projects.*]` never leak in.
pub fn parse_codex_root_model(toml_raw: &str) -> Option<String> {
    for line in toml_raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("model") {
            let rest = rest.trim_start();
            if let Some(rhs) = rest.strip_prefix('=') {
                let val = rhs
                    .split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Parses custom `[model_providers.<id>]` sections from `~/.codex/config.toml`.
pub fn parse_codex_custom_providers(toml_raw: &str) -> Vec<CodexCustomProvider> {
    let mut out = Vec::new();
    let mut cur_id: Option<String> = None;
    let mut cur_name = String::new();
    let mut cur_url = String::new();

    let flush = |id_opt: &mut Option<String>,
                 name: &mut String,
                 url: &mut String,
                 out: &mut Vec<CodexCustomProvider>| {
        if let Some(id) = id_opt.take() {
            out.push(CodexCustomProvider {
                name: if name.is_empty() { id.clone() } else { name.clone() },
                id,
                base_url: url.clone(),
            });
            name.clear();
            url.clear();
        }
    };

    for line in toml_raw.lines() {
        let tr = line.trim();
        if tr.is_empty() || tr.starts_with('#') {
            continue;
        }
        if tr.starts_with('[') && tr.ends_with(']') {
            let hdr = &tr[1..tr.len() - 1];
            if let Some(rest) = hdr.strip_prefix("model_providers.") {
                if !rest.contains('.') {
                    flush(&mut cur_id, &mut cur_name, &mut cur_url, &mut out);
                    cur_id = Some(rest.trim_matches('"').trim_matches('\'').to_string());
                    continue;
                }
            }
            flush(&mut cur_id, &mut cur_name, &mut cur_url, &mut out);
        } else if cur_id.is_some() {
            if let Some((k, v)) = tr.split_once('=') {
                let k = k.trim();
                let v = v
                    .split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if k == "name" {
                    cur_name = v.to_string();
                } else if k == "base_url" {
                    cur_url = v.to_string();
                }
            }
        }
    }
    flush(&mut cur_id, &mut cur_name, &mut cur_url, &mut out);
    out
}

/// Parses `~/.codex/models_cache.json` filtering out `visibility == "hide"` entries.
pub fn parse_codex_models_cache_json(raw: &str) -> Vec<CodexCachedModel> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(arr) = val.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in arr {
        let vis = item
            .get("visibility")
            .and_then(Value::as_str)
            .unwrap_or("list");
        if vis.eq_ignore_ascii_case("hide") || vis.eq_ignore_ascii_case("hidden") {
            continue;
        }
        let Some(slug) = item
            .get("slug")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if !seen.insert(slug.to_ascii_lowercase()) {
            continue;
        }
        let display_name = item
            .get("display_name")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(slug)
            .to_string();
        let mut levels = Vec::new();
        if let Some(lvls) = item
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
        {
            for l in lvls {
                if let Some(s) = l
                    .as_str()
                    .or_else(|| l.get("effort").and_then(Value::as_str))
                    .or_else(|| l.get("level").and_then(Value::as_str))
                {
                    let clean = s.trim();
                    if !clean.is_empty() && !levels.iter().any(|x: &String| x.eq_ignore_ascii_case(clean)) {
                        levels.push(clean.to_string());
                    }
                }
            }
        }
        out.push(CodexCachedModel {
            slug: slug.to_string(),
            display_name,
            reasoning_levels: levels,
            context_window: item.get("context_window").and_then(Value::as_u64).unwrap_or(0),
        });
    }
    out
}

pub fn parse_codex_models_cache_file(path: &Path) -> Vec<CodexCachedModel> {
    fs::read_to_string(path)
        .ok()
        .map(|raw| parse_codex_models_cache_json(&raw))
        .unwrap_or_default()
}

/// Returns supported reasoning effort levels for a Codex model slug from `~/.codex/models_cache.json`.
pub fn codex_reasoning_levels_for_model(slug: &str) -> Vec<String> {
    let Some(home) = user_home() else {
        return Vec::new();
    };
    let models = parse_codex_models_cache_file(&home.join(".codex").join("models_cache.json"));
    models
        .into_iter()
        .find(|m| m.slug.eq_ignore_ascii_case(slug.trim()))
        .map(|m| m.reasoning_levels)
        .unwrap_or_default()
}

/// Read the explicit root-level Codex window override; section values do not apply globally.
pub fn parse_codex_root_context_window(toml_raw: &str) -> Option<u64> {
    for line in toml_raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') { break; }
        if trimmed.starts_with('#') { continue; }
        if let Some(value) = trimmed.strip_prefix("model_context_window")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .and_then(|rhs| rhs.split('#').next())
            .and_then(|rhs| rhs.trim().replace('_', "").parse::<u64>().ok())
            .filter(|&n| n > 0)
        {
            return Some(value);
        }
    }
    None
}

fn codex_context_window_in_models(models: &[CodexCachedModel], label: &str) -> u64 {
    let slug = label.trim().strip_suffix(" (codex config)").unwrap_or(label.trim());
    models.iter()
        .find(|m| m.slug.eq_ignore_ascii_case(slug) || m.display_name.eq_ignore_ascii_case(slug))
        .map(|m| m.context_window)
        .unwrap_or(0)
}

/// Nakroth enables the 1M Codex window for GPT-6 Astra variants unless
/// the user has chosen an explicit root-level window in Codex config.
fn codex_extended_window_override(slug: &str, configured: Option<u64>) -> Option<u64> {
    let slug = slug.trim().strip_suffix(" (codex config)").unwrap_or(slug.trim());
    (configured.is_none() && ["gpt-6-astra", "gpt-6.1-astra", "gpt-6.2-astra"]
        .iter().any(|variant| slug.eq_ignore_ascii_case(variant)))
        .then_some(1_000_000)
}

fn codex_uses_official_provider(config: &str) -> bool {
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') { break; }
        if let Some(value) = line.strip_prefix("model_provider")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
        {
            return value.split('#').next().unwrap_or("").trim().trim_matches('"') == "openai";
        }
    }
    true
}

fn codex_configured_context_window() -> Option<u64> {
    let home = user_home()?;
    let config = fs::read_to_string(home.join(".codex").join("config.toml")).ok()?;
    parse_codex_root_context_window(&config)
}

/// CLI override required to make the displayed extended window effective.
pub fn codex_extended_window_for_model(slug: &str) -> Option<u64> {
    let config = user_home().and_then(|home| fs::read_to_string(home.join(".codex").join("config.toml")).ok());
    if !config.as_deref().map(codex_uses_official_provider).unwrap_or(true) {
        return None;
    }
    codex_extended_window_override(slug, config.as_deref().and_then(parse_codex_root_context_window))
}

/// Resolve the actual Codex window: user setting, Nakroth's launched override,
/// then Codex's advertised default for the model.
pub fn codex_context_window_for_model(slug: &str) -> u64 {
    if let Some(window) = codex_configured_context_window() {
        return window;
    }
    if let Some(window) = codex_extended_window_for_model(slug) {
        return window;
    }
    let Some(home) = user_home() else { return 0; };
    let models = parse_codex_models_cache_file(&home.join(".codex").join("models_cache.json"));
    codex_context_window_in_models(&models, slug)
}

/// The default capacity of a Codex-backed model in another agent's model picker.
/// A wrapper's own live usage notification always overrides this fallback.
fn codex_backed_context_window(model: &str, models: &[CodexCachedModel]) -> u64 {
    let Some(slug) = model.trim().strip_prefix("codex/") else { return 0; };
    let slug = slug.split(':').next().unwrap_or(slug);
    codex_context_window_in_models(models, slug)
}

fn catalog_context_window(catalog: &Value, model: &str) -> u64 {
    let Some((provider, id)) = model.split_once('/') else { return 0; };
    let Some(models) = catalog.get("providers").unwrap_or(catalog)
        .get(provider).and_then(|v| v.get("models")) else { return 0; };
    let entry = models.as_array().and_then(|items| items.iter().find(|item| {
        item.get("id").and_then(Value::as_str) == Some(id)
    })).or_else(|| models.get(id));
    entry.map(|item| ["contextWindow", "context_window"].iter()
        .find_map(|key| item.get(*key).and_then(Value::as_u64).filter(|v| *v > 0))
        .unwrap_or(0)).unwrap_or(0)
}

fn installed_pi_context_window(model: &str, omp: bool) -> u64 {
    let Some(home) = user_home() else { return 0; };
    let mut paths = Vec::new();
    if omp {
        for name in ["models.yml", "models.yaml", "models.json"] {
            paths.push(home.join(".omp").join("agent").join(name));
        }
    }
    paths.push(home.join(".pi").join("agent").join("models.json"));
    for path in paths {
        let Ok(raw) = fs::read_to_string(&path) else { continue; };
        let parsed: Option<Value> = if path.extension().and_then(|v| v.to_str()) == Some("json") {
            serde_json::from_str(&raw).ok()
        } else { serde_yaml::from_str(&raw).ok() };
        if let Some(value) = parsed {
            let limit = catalog_context_window(&value, model);
            if limit > 0 { return limit; }
        }
    }
    0
}

/// Resolve an effective default from the active agent and its model identifier.
/// Unknown custom gateways retain zero until the agent supplies a session limit.
pub fn context_window_for_provider_model(provider: &AgentProviderKind, model: &str) -> u64 {
    if matches!(provider, AgentProviderKind::NativeCustomOpenAiCompatible { .. }) {
        return 0;
    }
    if matches!(provider, AgentProviderKind::PiCli | AgentProviderKind::OmpCli) {
        let configured = installed_pi_context_window(model, *provider == AgentProviderKind::OmpCli);
        if configured > 0 { return configured; }
    }
    if *provider == AgentProviderKind::CodexCli {
        return codex_context_window_for_model(model);
    }
    if matches!(provider, AgentProviderKind::ClaudeCodeCli | AgentProviderKind::AntigravityCli
        | AgentProviderKind::OmpCli | AgentProviderKind::PiCli | AgentProviderKind::OpenCodeCli)
        && model.trim().starts_with("codex/")
    {
        if let Some(home) = user_home() {
            let models = parse_codex_models_cache_file(&home.join(".codex").join("models_cache.json"));
            let capacity = codex_backed_context_window(model, &models);
            if capacity > 0 { return capacity; }
        }
    }
    if *provider == AgentProviderKind::ClaudeCodeCli {
        crate::infer_context_window_for_model(model)
    } else {
        0
    }
}

/// Returns custom `[model_providers.*]` defined in `~/.codex/config.toml`.
pub fn discover_codex_custom_providers() -> Vec<CodexCustomProvider> {
    let Some(home) = user_home() else {
        return Vec::new();
    };
    fs::read_to_string(home.join(".codex").join("config.toml"))
        .ok()
        .map(|raw| parse_codex_custom_providers(&raw))
        .unwrap_or_default()
}

fn agy_models_cache_path() -> Option<PathBuf> {
    user_home().map(|h| h.join(".nakroth").join("agy_models_cache.json"))
}

/// Persists live ACP `availableModels` discovered from an active `agy` connection.
pub fn save_agy_live_models_cache(models: &[(String, String)]) {
    if models.is_empty() {
        return;
    }
    let Some(path) = agy_models_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let items: Vec<Value> = models
        .iter()
        .map(|(id, name)| serde_json::json!({ "id": id, "name": name }))
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&serde_json::json!({ "models": items })) {
        let _ = fs::write(path, json);
    }
}

/// Loads cached live `agy` ACP models (if previously discovered).
pub fn load_agy_live_models_cache() -> Vec<(String, String)> {
    let Some(path) = agy_models_cache_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_agy_available_models_payload(&raw)
}

/// Extracts `(id, label)` pairs from an `agy` ACP `session/new` / `availableModels` payload.
pub fn parse_agy_available_models_payload(raw: &str) -> Vec<(String, String)> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let arr_opt = val
        .get("models")
        .and_then(|m| m.get("availableModels").or(Some(m)))
        .and_then(Value::as_array)
        .or_else(|| val.get("availableModels").and_then(Value::as_array))
        .or_else(|| {
            val.get("result")
                .and_then(|r| r.get("models"))
                .and_then(|m| m.get("availableModels").or(Some(m)))
                .and_then(Value::as_array)
        });
    let Some(arr) = arr_opt else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in arr {
        let id_opt = item
            .get("modelId")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .or_else(|| item.as_str());
        if let Some(id) = id_opt.map(str::trim).filter(|s| !s.is_empty()) {
            if !seen.insert(id.to_ascii_lowercase()) {
                continue;
            }
            let name = item
                .get("name")
                .or_else(|| item.get("displayName"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            out.push((id.to_string(), name.to_string()));
        }
    }
    out
}

/// Canonical OAuth-only CLI login specification.
/// Only returns `Some((label, command))` for agents that genuinely use interactive OAuth login:
/// Primary: Antigravity (`agy`), Claude Code (`claude`), Codex CLI (`codex`).
/// Optional (when installed): GitHub Copilot (`gh`), Cursor (`cursor-agent`), Qwen (`qwen`).
/// Multi-provider / BYOK / config-based CLIs (`omp`, `pi`, `opencode`, `hermes`, `kimi`, `grok`,
/// `aider`, `goose`, `gemini`) return `None`.
pub fn cli_oauth_login_spec(kind: &AgentProviderKind) -> Option<(&'static str, &'static str)> {
    match kind {
        AgentProviderKind::AntigravityCli => Some(("Login via agy", "agy acp --login")),
        AgentProviderKind::ClaudeCodeCli => Some(("Login via claude", "claude auth login")),
        AgentProviderKind::CodexCli => Some(("Login via codex", "codex login")),
        AgentProviderKind::GitHubCopilotCli => Some(("Login via gh", "gh auth login")),
        AgentProviderKind::CursorAgentCli => Some(("Login via cursor", "cursor-agent login")),
        AgentProviderKind::QwenCodeCli => Some(("Login via qwen", "qwen")),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CliAuthState {
    SignedIn(String),
    NotSignedIn,
    ConfigBased,
    NotApplicable,
}

impl CliAuthState {
    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::SignedIn(_) => "Signed in",
            Self::NotSignedIn => "Not signed in",
            Self::ConfigBased => "Own config",
            Self::NotApplicable => "Local",
        }
    }
}

fn github_hosts_has_token(raw: &str) -> bool {
    raw.lines().any(|line| {
        let Some(token) = line.trim().strip_prefix("oauth_token:") else { return false };
        let token = token.trim();
        !token.is_empty() && !matches!(token, "''" | "\"\"" | "null" | "~")
    })
}

/// Detects local sign-in status for OAuth CLI agents without spawning any subprocesses.
pub fn detect_cli_auth_status(kind: &AgentProviderKind) -> CliAuthState {
    let Some(home) = user_home() else {
        return CliAuthState::NotSignedIn;
    };
    match kind {
        AgentProviderKind::CodexCli => {
            let p = home.join(".codex").join("auth.json");
            if let Ok(raw) = fs::read_to_string(&p) {
                if raw.contains("access_token")
                    || raw.contains("OPENAI_API_KEY")
                    || raw.contains("tokens")
                {
                    return CliAuthState::SignedIn("~/.codex/auth.json".into());
                }
            }
            if std::env::var("OPENAI_API_KEY")
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
            {
                return CliAuthState::SignedIn("OPENAI_API_KEY".into());
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::ClaudeCodeCli => {
            for p in [
                home.join(".claude").join(".credentials.json"),
                home.join(".claude.json"),
            ] {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if raw.contains("claudeAiOauth")
                        || raw.contains("oauthAccount")
                        || raw.contains("accessToken")
                    {
                        return CliAuthState::SignedIn("~/.claude".into());
                    }
                }
            }
            if std::env::var("ANTHROPIC_API_KEY")
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
            {
                return CliAuthState::SignedIn("ANTHROPIC_API_KEY".into());
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::AntigravityCli => {
            for p in [
                home.join(".gemini").join("antigravity").join("auth.json"),
                home.join(".gemini").join("oauth_creds.json"),
                home.join(".gemini").join("google_accounts.json"),
                home.join(".config").join("agy").join("auth.json"),
            ] {
                if p.is_file() && fs::metadata(&p).map(|m| m.len() > 4).unwrap_or(false) {
                    return CliAuthState::SignedIn("Google / agy".into());
                }
            }
            if home.join(".gemini").join("antigravity").is_dir() {
                return CliAuthState::SignedIn("~/.gemini/antigravity".into());
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::GitHubCopilotCli => {
            if ["GH_TOKEN", "GITHUB_TOKEN"].iter().any(|key|
                std::env::var(key).is_ok_and(|value| !value.trim().is_empty())) {
                return CliAuthState::SignedIn("GitHub CLI environment".into());
            }
            let candidates = if let Some(config_dir) = std::env::var_os("GH_CONFIG_DIR").filter(|path| !path.is_empty()) {
                vec![PathBuf::from(config_dir).join("hosts.yml")]
            } else {
                vec![
                    home.join(".config").join("gh").join("hosts.yml"),
                    home.join("AppData").join("Roaming").join("GitHub CLI").join("hosts.yml"),
                ]
            };
            for p in candidates {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if github_hosts_has_token(&raw) {
                        return CliAuthState::SignedIn("GitHub CLI".into());
                    }
                }
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::CursorAgentCli => {
            for p in [
                home.join(".cursor").join("auth.json"),
                home.join(".config").join("cursor").join("auth.json"),
            ] {
                if p.is_file() {
                    return CliAuthState::SignedIn("Cursor".into());
                }
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::QwenCodeCli => {
            for p in [
                home.join(".qwen").join("oauth_creds.json"),
                home.join(".qwen").join("settings.json"),
            ] {
                if p.is_file() {
                    return CliAuthState::SignedIn("~/.qwen".into());
                }
            }
            CliAuthState::NotSignedIn
        }
        AgentProviderKind::NativeOllamaLocal => CliAuthState::NotApplicable,
        _ => CliAuthState::ConfigBased,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDiagnosticRow {
    pub key: String,
    pub name: String,
    pub installed: bool,
    pub binary_path: String,
    pub auth_state: CliAuthState,
    pub login_cmd: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentDoctorReport {
    pub agents: Vec<AgentDiagnosticRow>,
    pub ollama_online: bool,
    pub ollama_model_count: usize,
    pub mcp_server_count: usize,
    pub mcp_sources: Vec<String>,
    pub skills_total: usize,
}

/// Runs a fast non-destructive environment diagnostic (`Doctor`) across CLI agents,
/// auth state, Ollama local endpoint, multi-source MCP servers, and global/project skills.
pub fn run_agent_environment_diagnostics(project_root: &Path) -> EnvironmentDoctorReport {
    let providers = discover_synced_providers();
    let mut agents = Vec::new();
    for p in providers {
        if matches!(
            p.kind,
            AgentProviderKind::NativeAnthropic
                | AgentProviderKind::NativeOpenAi
                | AgentProviderKind::NativeGemini
                | AgentProviderKind::NativeDeepSeek
                | AgentProviderKind::NativeOllamaLocal
                | AgentProviderKind::NativeCustomOpenAiCompatible { .. }
        ) {
            continue;
        }
        let auth_state = if p.installed {
            detect_cli_auth_status(&p.kind)
        } else {
            CliAuthState::NotApplicable
        };
        let login_cmd = cli_oauth_login_spec(&p.kind).map(|(_, cmd)| cmd.to_string());
        let notes = if !p.installed {
            "Not installed on PATH".to_string()
        } else {
            match &auth_state {
                CliAuthState::SignedIn(src) => format!("Ready ({src})"),
                CliAuthState::NotSignedIn => "Installed — sign in required".to_string(),
                CliAuthState::ConfigBased => "Installed — uses local config / BYOK".to_string(),
                CliAuthState::NotApplicable => "Ready".to_string(),
            }
        };
        agents.push(AgentDiagnosticRow {
            key: agent_key_for_provider(&p.kind).to_string(),
            name: p.display_name,
            installed: p.installed,
            binary_path: p
                .binary_path
                .map(|b| b.display().to_string())
                .unwrap_or_default(),
            auth_state,
            login_cmd,
            notes,
        });
    }

    let ollama_models = fetch_ollama_local_models();
    let mcps = scan_discovered_mcp_servers(project_root);
    let mut mcp_sources: Vec<String> = mcps.iter().map(|m| m.source.clone()).collect();
    mcp_sources.sort();
    mcp_sources.dedup();
    let (_, skills_total) = scan_global_agent_skills(project_root, 1);

    EnvironmentDoctorReport {
        agents,
        ollama_online: !ollama_models.is_empty(),
        ollama_model_count: ollama_models.len(),
        mcp_server_count: mcps.len(),
        mcp_sources,
        skills_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codex_cache_and_strict_config_toml() {
        let toml = r#"
model = "gpt-6.2-astra"
model_provider = "openai"

[model_providers.modelrouter]
name = "ModelRouter"
base_url = "https://modelrouter.id/v1"

[tui.model_availability_nux]
"gpt-6.1-sol" = 4
"#;
        assert_eq!(parse_codex_root_model(toml).as_deref(), Some("gpt-6.2-astra"));
        assert_eq!(parse_codex_root_context_window(toml), None);
        assert_eq!(parse_codex_root_context_window("model_context_window = 1_000_000\n[profiles.large]\nmodel_context_window = 272000"), Some(1_000_000));
        assert_eq!(parse_codex_root_context_window("[profiles.large]\nmodel_context_window = 1_000_000"), None);
        let provs = parse_codex_custom_providers(toml);
        assert_eq!(provs.len(), 1);
        assert_eq!(provs[0].id, "modelrouter");
        assert_eq!(provs[0].base_url, "https://modelrouter.id/v1");

        let cache = r#"{
            "models": [
                {"slug":"gpt-6.2-sol","display_name":"GPT-6.2-Sol","visibility":"list","context_window":500000,"supported_reasoning_levels":["low","medium","high"]},
                {"slug":"gpt-reserve","display_name":"GPT-Reserve","visibility":"hide"}
            ]
        }"#;
        let parsed = parse_codex_models_cache_json(cache);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].slug, "gpt-6.2-sol");
        assert_eq!(parsed[0].context_window, 500_000);
        assert_eq!(codex_context_window_in_models(&parsed, "gpt-6.2-sol (codex config)"), 500_000);
        assert_eq!(codex_context_window_in_models(&parsed, "GPT-6.2-Sol"), 500_000);
        assert_eq!(codex_backed_context_window("codex/gpt-6.2-sol:high", &parsed), 500_000);
        assert_eq!(codex_backed_context_window("openai/gpt-6.2-sol", &parsed), 0);
        assert_eq!(codex_backed_context_window("codex/unknown", &parsed), 0);
        assert_eq!(codex_extended_window_override("gpt-6.2-astra", None), Some(1_000_000));
        assert_eq!(codex_extended_window_override("gpt-6.2-astra (codex config)", None), Some(1_000_000));
        assert_eq!(codex_extended_window_override("gpt-6.2-astra", Some(272_000)), None);
        assert_eq!(codex_extended_window_override("gpt-6-astra", None), Some(1_000_000));
        assert_eq!(codex_extended_window_override("gpt-6.1-astra", None), Some(1_000_000));
        assert_eq!(codex_extended_window_override("gpt-6.2-sol", None), None);
        assert!(!codex_uses_official_provider("model_provider = \"router\"\nmodel = \"gpt-6.2-astra\""));
        assert!(codex_uses_official_provider("model_provider = \"openai\"\nmodel = \"gpt-6.2-astra\""));
        assert!(codex_uses_official_provider("model = \"gpt-6.2-astra\""));
        assert_eq!(parsed[0].reasoning_levels, vec!["low", "medium", "high"]);
    }

    #[test]
    fn oauth_login_spec_excludes_config_based_agents() {
        assert!(cli_oauth_login_spec(&AgentProviderKind::AntigravityCli).is_some());
        assert!(cli_oauth_login_spec(&AgentProviderKind::ClaudeCodeCli).is_some());
        assert!(cli_oauth_login_spec(&AgentProviderKind::CodexCli).is_some());
        assert!(cli_oauth_login_spec(&AgentProviderKind::OmpCli).is_none());
        assert!(cli_oauth_login_spec(&AgentProviderKind::OpenCodeCli).is_none());
        assert!(cli_oauth_login_spec(&AgentProviderKind::PiCli).is_none());
        assert!(cli_oauth_login_spec(&AgentProviderKind::HermesCli).is_none());
        assert!(cli_oauth_login_spec(&AgentProviderKind::GeminiCli).is_none());
    }

    #[test]
    fn nk04_no_phantom_server() {
        let disabled = ["zephyr", "dev", "de.v", "empty", "nested", "remote-a", "case"]
            .map(String::from);
        let config = r#"
            [mcp_servers.dev]
            command = "local"
            [mcp_servers.empty]
            url = ""
            [mcp_servers.nested]
            [mcp_servers.nested.env]
            command = "not a transport"
            [mcp_servers."remote-a"] # HTTP
            url = 'https://example.test'
            [mcp_servers.Case]
            command = "case-sensitive"
        "#;
        assert_eq!(codex_mcp_overrides(config, &disabled), [
            "-c", "mcp_servers.dev.enabled=false", "-c", "mcp_servers.remote-a.enabled=false",
        ]);
        assert!(codex_mcp_overrides(config, &["de.v".into()]).is_empty());
        assert!(codex_mcp_overrides("", &disabled).is_empty());
        let inline = r#"[mcp_servers]
            dev = { command = 'local' }
            [other]
            description = '''
            [mcp_servers.zephyr]
            url = 'https://example.test'
            '''"#;
        assert_eq!(codex_mcp_overrides(inline, &disabled), ["-c", "mcp_servers.dev.enabled=false"]);
    }

    #[test]
    fn parses_agy_live_models_and_adds_workspace_mcp() {
        let payload = r#"{"result":{"models":{"availableModels":[{"modelId":"gemini-4-neon-high","name":"Gemini 4 Neon High"}]}}}"#;
        let mods = parse_agy_available_models_payload(payload);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].0, "gemini-4-neon-high");

        let tmp = std::env::temp_dir().join("nakroth-test-mcp-add");
        let _ = fs::create_dir_all(&tmp);
        let p = add_workspace_mcp_server(&tmp, "demo-mcp", "npx", &["-y".into(), "demo".into()])
            .expect("write .mcp.json");
        let found = scan_discovered_mcp_servers(&tmp);
        assert!(found.iter().any(|m| m.name == "demo-mcp" && m.source == "Workspace"));
        let _ = fs::remove_file(p);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn formats_relative_ages_like_nakroth() {
        let now = now_epoch_secs();
        assert_eq!(format_relative_age(now.saturating_sub(420)), "7m");
        assert_eq!(format_relative_age(now.saturating_sub(3600 * 3)), "3h");
        assert_eq!(format_relative_age(now.saturating_sub(86400 * 21)), "21d");
    }

    #[test]
    fn encodes_windows_project_path_for_claude_dir() {
        let p = PathBuf::from(r"D:\Nakroth\App");
        assert_eq!(encode_claude_project_dir(&p), "D--Nakroth-App");
    }

    #[test]
    fn parses_claude_jsonl_and_replays_turns() {
        let tmp = std::env::temp_dir().join("nakroth-test-claude-session.jsonl");
        let content = concat!(
            "{\"type\":\"user\",\"sessionId\":\"abc-123\",\"cwd\":\"D:\\\\Nakroth\\\\App\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Halo Nakroth\"}]}}\n",
            "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"Siap bos!\"}],\"usage\":{\"input_tokens\":500,\"output_tokens\":250}}}\n"
        );
        fs::write(&tmp, content).unwrap();
        let sess = parse_claude_session_header(
            &tmp,
            now_epoch_secs().saturating_sub(120),
            content.len() as u64,
            Path::new(r"D:\Nakroth\App"),
            "D--Nakroth-App",
        )
        .expect("should parse claude session");
        assert_eq!(sess.session_id, "abc-123");
        assert_eq!(sess.title, "Halo Nakroth");
        assert!(sess.is_current_project);
        let (turns, tok) = load_past_session_transcript(&sess);
        assert_eq!(turns.len(), 2);
        assert_eq!(tok, 750);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn reads_pi_and_omp_catalog_context_without_cross_provider_leakage() {
        let json = serde_json::json!({"providers": {
            "one": {"models": [{"id":"shared", "contextWindow":64000}, {"id":"zero-first", "contextWindow":0, "context_window":96000}]},
            "two": {"models": {"shared": {"contextWindow":128000}}}
        }});
        assert_eq!(catalog_context_window(&json, "one/shared"), 64000);
        assert_eq!(catalog_context_window(&json, "one/zero-first"), 96000);
        assert_eq!(catalog_context_window(&json, "two/shared"), 128000);
        assert_eq!(catalog_context_window(&json, "shared"), 0);
    }

    #[test]
    fn retains_provider_reported_context_per_model() {
        let payload = r#"{"data":[{"id":"shared","context_length":131072},{"id":"unknown","max_output_tokens":8192},{"id":"bad","context_window":0}],"models":[{"name":"models/gemini-x","inputTokenLimit":1048576}]}"#;
        let models = parse_models_with_context(payload).unwrap();
        assert_eq!(models.context_windows.get("shared"), Some(&131072));
        assert_eq!(models.context_windows.get("gemini-x"), Some(&1048576));
        assert!(!models.context_windows.contains_key("unknown"));
        assert!(!models.context_windows.contains_key("bad"));
        assert_eq!(models.ids.len(), 4);
        let zero_then_valid = parse_models_with_context(r#"{"data":[{"id":"fallback","context_length":0,"contextWindow":64000}]}"#).unwrap();
        assert_eq!(zero_then_valid.context_windows.get("fallback"), Some(&64000));
    }

    #[test]
    fn custom_gateway_does_not_inherit_named_model_context() {
        let provider = AgentProviderKind::NativeCustomOpenAiCompatible {
            base_url: "conn-1".to_string(),
        };
        assert_eq!(context_window_for_provider_model(&provider, "claude-sonnet-4"), 0);
        assert_eq!(context_window_for_provider_model(&AgentProviderKind::OpenCodeCli, "claude-sonnet-5"), 0);
    }

    #[test]
    fn parses_openai_anthropic_ollama_and_gemini_model_lists() {
        let openai = r#"{"data":[{"id":"gpt-4.1"},{"id":"o3"},{"id":"gpt-4.1"}]}"#;
        assert_eq!(
            parse_models_json_payload(openai).unwrap(),
            vec!["gpt-4.1".to_string(), "o3".to_string()]
        );
        let ollama = r#"{"models":[{"name":"qwen2.5-coder:14b"},{"name":"deepseek-r1:8b"}]}"#;
        assert_eq!(
            parse_models_json_payload(ollama).unwrap(),
            vec!["deepseek-r1:8b".to_string(), "qwen2.5-coder:14b".to_string()]
        );
        let gemini = r#"{"models":[{"name":"models/gemini-2.5-pro"}]}"#;
        assert_eq!(
            parse_models_json_payload(gemini).unwrap(),
            vec!["gemini-2.5-pro".to_string()]
        );
    }

    #[test]
    fn github_hosts_without_token_are_not_signed_in() {
        assert!(!github_hosts_has_token("github.com:\n  user: sample\n"));
        assert!(!github_hosts_has_token("github.com:\n  user: sample\n  oauth_token: ''\n"));
        assert!(github_hosts_has_token("github.com:\n  user: sample\n  oauth_token: gh_example\n"));
    }

    #[test]
    fn scans_dot_agents_skills_and_nested_two_level_categories() {
        let tmp = std::env::temp_dir().join("nakroth-test-dot-agents-skills");
        let _ = fs::remove_dir_all(&tmp);
        let direct = tmp.join(".agents").join("skills").join("nakroth-direct-test-skill");
        let nested = tmp
            .join(".agents")
            .join("skills")
            .join("engineering")
            .join("nakroth-nested-test-skill");
        fs::create_dir_all(&direct).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(
            direct.join("SKILL.md"),
            "---\nname: nakroth-direct-test-skill\ndescription: Direct agent skill\n---\nBody",
        )
        .unwrap();
        fs::write(
            nested.join("SKILL.md"),
            "---\nname: nakroth-nested-test-skill\ndescription: Nested agent skill\n---\nBody",
        )
        .unwrap();

        let (found, total) = scan_global_agent_skills(&tmp, 5000);
        assert!(total >= 2);
        assert!(found.iter().any(|s| s.name == "nakroth-direct-test-skill" && s.source_agent == "Agents (Project)"));
        assert!(found.iter().any(|s| s.name == "nakroth-nested-test-skill" && s.source_agent == "Agents (Project)"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
