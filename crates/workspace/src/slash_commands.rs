use acp_client::sync::{agent_key_for_provider, DiscoveredGlobalSkill};
use acp_client::{AgentPermissionPolicy, AgentProviderKind, CliConnectorSpec, ReadinessStatus};
use agent_panel::chat::{AgentThread, TranscriptBlock};
use agent_panel::companion_bar::format_compact_tokens;
use power_studios::memory_bank::{AgentMemoryBank, MemoryRecord};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Result of attempting to resolve a user chat input as a local or rewritten `/` slash command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommandOutcome {
    /// Input is either not a slash command or matches a registered project/global skill to pass through.
    NotASlashCommand,
    /// Handled immediately in-process (<10ms) with a Markdown reply rendered in the transcript.
    HandledLocally {
        markdown_reply: String,
        celebrate: bool,
    },
    /// Clears the active thread transcript.
    ClearThread,
    /// Triggers conversation context compaction on the active thread.
    CompactThread,
    /// Executes a shell command in the workspace terminal/runner.
    RunShell(String),
    /// Adds a new item to the workspace AI Todos board.
    AddTodo(String),
    /// Opens the workspace git diff review view.
    OpenDiffReview,
    /// Switches the active thread's permission/approval policy.
    SwitchApprovalPolicy(AgentPermissionPolicy),
    /// Switches the active thread's model (and live-switches OMP RPC if warm).
    SwitchModel(String),
    /// Switches the active thread's reasoning effort / thinking level.
    SwitchEffort(String),
    /// Passes a native slash command straight through to the active CLI agent without local rewriting.
    ForwardToAgentCli(String),
    /// Rewrites the user prompt into a structured prompt sent to the active AI agent.
    RewritePromptForAgent(String),
}

/// Read-only snapshot of live workspace and active thread state passed to slash command handlers.
pub struct SlashContextSnapshot<'a> {
    pub thread: &'a AgentThread,
    pub provider: &'a AgentProviderKind,
    pub model: &'a str,
    pub policy: AgentPermissionPolicy,
    pub effort: &'a str,
    pub project_path: &'a Path,
    pub git_branch: &'a str,
    pub ram_label: &'a str,
    pub todo_count: usize,
    /// Todo items as `(content, status)` (also tolerates `(status, content)` gracefully).
    pub todo_items: Vec<(String, String)>,
    /// Configured MCP servers as `(server_name, enabled)`.
    pub mcp_servers: Vec<(String, bool)>,
    /// Loaded project-local skills as `(name, description)`.
    pub loaded_skills: Vec<(String, String)>,
    pub discovered_global_skills: &'a [DiscoveredGlobalSkill],
    pub cli_connectors: &'a [(CliConnectorSpec, ReadinessStatus)],
    pub computer_use_allowed: bool,
    /// True when the active provider has a ready local CLI binary (enables native CLI passthrough).
    pub has_ready_cli: bool,
    /// Discovered/available model IDs for the active provider (used by `/model` and `/models`).
    pub available_models: Vec<String>,
}

/// Public catalog descriptor shared between `/` composer autocomplete, `/help`, and slash dispatch.
#[derive(Debug, Clone, Copy)]
pub struct SlashCatalogItem {
    pub name: &'static str,
    pub usage: &'static str,
    pub insert_text: &'static str,
    pub description: &'static str,
    pub auto_submit: bool,
}

const WORKSPACE_CORE_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem {
        name: "clear",
        usage: "/clear",
        insert_text: "/clear",
        description: "Workspace — clear current thread messages",
        auto_submit: true,
    },
    SlashCatalogItem {
        name: "run",
        usage: "/run <command>",
        insert_text: "/run ",
        description: "Workspace — run a shell command in the workspace",
        auto_submit: false,
    },
    SlashCatalogItem {
        name: "todo",
        usage: "/todo <task>",
        insert_text: "/todo ",
        description: "Workspace — add an item to the AI Todo Board",
        auto_submit: false,
    },
    SlashCatalogItem {
        name: "todos",
        usage: "/todos",
        insert_text: "/todos",
        description: "Workspace — list AI Todo Board items",
        auto_submit: true,
    },
    SlashCatalogItem {
        name: "fork",
        usage: "/fork [tab-name]",
        insert_text: "/fork ",
        description: "Workspace — fork current conversation into a new tab",
        auto_submit: false,
    },
    SlashCatalogItem {
        name: "help",
        usage: "/help",
        insert_text: "/help",
        description: "Workspace — show commands supported by active agent",
        auto_submit: true,
    },
];

const CLAUDE_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "doctor", usage: "/doctor", insert_text: "/doctor", description: "Claude Code — check CLI, auth, MCP & skills health", auto_submit: true },
    SlashCatalogItem { name: "cost", usage: "/cost", insert_text: "/cost", description: "Claude Code — session token usage & USD cost", auto_submit: true },
    SlashCatalogItem { name: "context", usage: "/context", insert_text: "/context", description: "Claude Code — context window meter & breakdown", auto_submit: true },
    SlashCatalogItem { name: "memory", usage: "/memory [filter]", insert_text: "/memory ", description: "Claude Code — inspect CLAUDE.md & Memory Bank", auto_submit: false },
    SlashCatalogItem { name: "init", usage: "/init", insert_text: "/init", description: "Claude Code — scaffold CLAUDE.md in project root", auto_submit: true },
    SlashCatalogItem { name: "pr-comments", usage: "/pr-comments [pr]", insert_text: "/pr-comments ", description: "Claude Code — fetch & address PR review comments", auto_submit: false },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "Claude Code — compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "review", usage: "/review [focus]", insert_text: "/review", description: "Claude Code — review modified git diff", auto_submit: true },
    SlashCatalogItem { name: "plan", usage: "/plan <task>", insert_text: "/plan ", description: "Claude Code — draft step-by-step plan before editing", auto_submit: false },
    SlashCatalogItem { name: "model", usage: "/model <id>", insert_text: "/model ", description: "Claude Code — switch active Claude model", auto_submit: false },
    SlashCatalogItem { name: "stats", usage: "/stats", insert_text: "/stats", description: "Claude Code — session message & token statistics", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Claude Code — live session, MCP & workspace status", auto_submit: true },
];

const CODEX_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "diff", usage: "/diff", insert_text: "/diff", description: "Codex — inspect current git working diff", auto_submit: true },
    SlashCatalogItem { name: "approvals", usage: "/approvals <read-only|auto|full>", insert_text: "/approvals ", description: "Codex — switch sandbox approval mode", auto_submit: false },
    SlashCatalogItem { name: "review", usage: "/review [focus]", insert_text: "/review", description: "Codex — review workspace git diff", auto_submit: true },
    SlashCatalogItem { name: "init", usage: "/init", insert_text: "/init", description: "Codex — scaffold AGENTS.md instructions", auto_submit: true },
    SlashCatalogItem { name: "model", usage: "/model <slug>", insert_text: "/model ", description: "Codex — switch active Codex / OpenAI model", auto_submit: false },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "Codex — compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Codex — live sandbox, config & session status", auto_submit: true },
];

const ANTIGRAVITY_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "plan", usage: "/plan <task>", insert_text: "/plan ", description: "Antigravity — structured plan before coding (native)", auto_submit: false },
    SlashCatalogItem { name: "goal", usage: "/goal <task>", insert_text: "/goal ", description: "Antigravity — autonomous plan-implement-verify loop (native)", auto_submit: false },
    SlashCatalogItem { name: "boost", usage: "/boost <task>", insert_text: "/boost ", description: "Antigravity — deep multi-perspective pass (native)", auto_submit: false },
    SlashCatalogItem { name: "grill-me", usage: "/grill-me <topic>", insert_text: "/grill-me ", description: "Antigravity — interactive design interview (native)", auto_submit: false },
    SlashCatalogItem { name: "learn", usage: "/learn [cat:] <rule>", insert_text: "/learn ", description: "Antigravity — persist rule into Memory Bank", auto_submit: false },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "Antigravity — compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Antigravity — live ACP session & workspace status", auto_submit: true },
];

const OMP_PI_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "model", usage: "/model <provider/id>", insert_text: "/model ", description: "OMP/Pi — live-switch RPC model without restarting", auto_submit: false },
    SlashCatalogItem { name: "thinking", usage: "/thinking <off|low|medium|high|max>", insert_text: "/thinking ", description: "OMP/Pi — live-switch reasoning effort level", auto_submit: false },
    SlashCatalogItem { name: "skills", usage: "/skills", insert_text: "/skills", description: "OMP/Pi — list active OMP/Pi & project skills", auto_submit: true },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "OMP/Pi — compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "OMP/Pi — live RPC worker, model & effort status", auto_submit: true },
];

const OPENCODE_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "models", usage: "/models", insert_text: "/models", description: "OpenCode — list configured OpenCode models", auto_submit: true },
    SlashCatalogItem { name: "model", usage: "/model <provider/id>", insert_text: "/model ", description: "OpenCode — switch active OpenCode model", auto_submit: false },
    SlashCatalogItem { name: "share", usage: "/share", insert_text: "/share", description: "OpenCode — share current session (native CLI)", auto_submit: true },
    SlashCatalogItem { name: "undo", usage: "/undo", insert_text: "/undo", description: "OpenCode — revert last agent turn (native CLI)", auto_submit: true },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "OpenCode — compact OpenCode session context", auto_submit: true },
    SlashCatalogItem { name: "init", usage: "/init", insert_text: "/init", description: "OpenCode — scaffold AGENTS.md in project root", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "OpenCode — live OpenCode session & workspace status", auto_submit: true },
];

const GEMINI_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "compress", usage: "/compress", insert_text: "/compress", description: "Gemini CLI — compress chat history context", auto_submit: true },
    SlashCatalogItem { name: "tools", usage: "/tools", insert_text: "/tools", description: "Gemini CLI — list active tools & MCP servers", auto_submit: true },
    SlashCatalogItem { name: "stats", usage: "/stats", insert_text: "/stats", description: "Gemini CLI — session token & usage statistics", auto_submit: true },
    SlashCatalogItem { name: "memory", usage: "/memory [filter]", insert_text: "/memory ", description: "Gemini CLI — inspect GEMINI.md & Memory Bank", auto_submit: false },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Gemini CLI — live session & workspace status", auto_submit: true },
];

const CURSOR_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "plan", usage: "/plan <task>", insert_text: "/plan ", description: "Cursor Agent — plan changes before editing", auto_submit: false },
    SlashCatalogItem { name: "review", usage: "/review [focus]", insert_text: "/review", description: "Cursor Agent — review current git diff", auto_submit: true },
    SlashCatalogItem { name: "diff", usage: "/diff", insert_text: "/diff", description: "Cursor Agent — open workspace git diff", auto_submit: true },
    SlashCatalogItem { name: "model", usage: "/model <id>", insert_text: "/model ", description: "Cursor Agent — switch active model", auto_submit: false },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "Cursor Agent — compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Cursor Agent — live session & workspace status", auto_submit: true },
];

const COPILOT_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "explain", usage: "/explain <target>", insert_text: "/explain ", description: "GitHub Copilot — explain code or command", auto_submit: false },
    SlashCatalogItem { name: "fix", usage: "/fix <issue>", insert_text: "/fix ", description: "GitHub Copilot — diagnose & fix issue", auto_submit: false },
    SlashCatalogItem { name: "tests", usage: "/tests <target>", insert_text: "/tests ", description: "GitHub Copilot — generate unit tests", auto_submit: false },
    SlashCatalogItem { name: "review", usage: "/review [focus]", insert_text: "/review", description: "GitHub Copilot — review current git diff", auto_submit: true },
    SlashCatalogItem { name: "model", usage: "/model <id>", insert_text: "/model ", description: "GitHub Copilot — switch active model", auto_submit: false },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "GitHub Copilot — live session & workspace status", auto_submit: true },
];

const GENERIC_AGENT_COMMANDS: &[SlashCatalogItem] = &[
    SlashCatalogItem { name: "model", usage: "/model <id>", insert_text: "/model ", description: "Switch active AI model", auto_submit: false },
    SlashCatalogItem { name: "plan", usage: "/plan <task>", insert_text: "/plan ", description: "Draft implementation plan before editing", auto_submit: false },
    SlashCatalogItem { name: "review", usage: "/review [focus]", insert_text: "/review", description: "Review modified git diff", auto_submit: true },
    SlashCatalogItem { name: "skills", usage: "/skills", insert_text: "/skills", description: "List loaded skills for this agent", auto_submit: true },
    SlashCatalogItem { name: "tools", usage: "/tools", insert_text: "/tools", description: "List active MCP servers & tools", auto_submit: true },
    SlashCatalogItem { name: "compact", usage: "/compact", insert_text: "/compact", description: "Compact conversation context", auto_submit: true },
    SlashCatalogItem { name: "status", usage: "/status", insert_text: "/status", description: "Live agent & workspace status", auto_submit: true },
];

/// Returns the authentic, distinct slash command catalog for the given AI provider:
/// provider-native commands first, followed by minimal Nakroth workspace controls (`/clear`, `/run`, `/todo`).
pub fn catalog_for_provider(provider: &AgentProviderKind) -> Vec<SlashCatalogItem> {
    let mut out = match provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => CLAUDE_COMMANDS.to_vec(),
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => CODEX_COMMANDS.to_vec(),
        AgentProviderKind::AntigravityCli => ANTIGRAVITY_COMMANDS.to_vec(),
        AgentProviderKind::OmpCli | AgentProviderKind::PiCli => OMP_PI_COMMANDS.to_vec(),
        AgentProviderKind::OpenCodeCli => OPENCODE_COMMANDS.to_vec(),
        AgentProviderKind::GeminiCli | AgentProviderKind::NativeGemini => GEMINI_COMMANDS.to_vec(),
        AgentProviderKind::CursorAgentCli => CURSOR_COMMANDS.to_vec(),
        AgentProviderKind::GitHubCopilotCli => COPILOT_COMMANDS.to_vec(),
        _ => GENERIC_AGENT_COMMANDS.to_vec(),
    };
    for core in WORKSPACE_CORE_COMMANDS {
        if !out.iter().any(|c| c.name == core.name) {
            out.push(*core);
        }
    }
    out
}

fn is_known_any_agent_command(cmd_lower: &str) -> bool {
    const ALL_SETS: &[&[SlashCatalogItem]] = &[
        CLAUDE_COMMANDS,
        CODEX_COMMANDS,
        ANTIGRAVITY_COMMANDS,
        OMP_PI_COMMANDS,
        OPENCODE_COMMANDS,
        GEMINI_COMMANDS,
        CURSOR_COMMANDS,
        COPILOT_COMMANDS,
        GENERIC_AGENT_COMMANDS,
        WORKSPACE_CORE_COMMANDS,
    ];
    ALL_SETS
        .iter()
        .any(|set| set.iter().any(|c| c.name == cmd_lower))
}

/// Returns the canonical path to Nakroth's persistent cross-session SQLite Memory Bank.
pub fn memory_bank_db_path() -> PathBuf {
    paths::app_data_dir().join("agent_memory.sqlite")
}

/// Executes a `/` slash command locally or rewrites it into an agent prompt.
///
/// Unknown slash commands that do not match any loaded project/global skill are caught immediately
/// (`0ms`) by the smart typo detector so they never waste an LLM round-trip.
pub fn try_execute_slash_command(
    raw_input: &str,
    ctx: &SlashContextSnapshot<'_>,
) -> SlashCommandOutcome {
    let trimmed = raw_input.trim();
    if !trimmed.starts_with('/') || trimmed.len() == 1 {
        return SlashCommandOutcome::NotASlashCommand;
    }

    let after_slash = &trimmed[1..];
    let (raw_cmd, raw_args) = match after_slash.find(char::is_whitespace) {
        Some(idx) => (&after_slash[..idx], after_slash[idx..].trim()),
        None => (after_slash, ""),
    };
    if raw_cmd.is_empty() {
        return SlashCommandOutcome::NotASlashCommand;
    }

    let cmd = raw_cmd.to_ascii_lowercase();
    let args = raw_args.trim();

    // Enforce authentic per-agent command boundaries:
    // `/mcp` and registered skills always pass;
    // otherwise the command MUST belong to the active provider's catalog!
    let is_studio_cmd = matches!(cmd.as_str(), "mcp");
    let provider_catalog = catalog_for_provider(ctx.provider);
    let supported_by_active = is_studio_cmd
        || provider_catalog.iter().any(|c| c.name == cmd.as_str());

    if !supported_by_active {
        if matches_registered_skill(&cmd, ctx) {
            return SlashCommandOutcome::NotASlashCommand;
        }
        if is_known_any_agent_command(&cmd) {
            let native_list: Vec<&str> = provider_catalog
                .iter()
                .filter(|c| !WORKSPACE_CORE_COMMANDS.iter().any(|w| w.name == c.name))
                .map(|c| c.usage)
                .collect();
            return SlashCommandOutcome::HandledLocally {
                markdown_reply: format!(
                    "### `/{cmd}` is not a command for **{}**\n\n\
                     Each AI agent in Nakroth uses its own native slash commands.\n\n\
                     **Available commands for {}:**\n- `{}`\n\n\
                     _Run `/help` for details or switch agents in the composer bar._",
                    provider_display_name(ctx.provider),
                    provider_display_name(ctx.provider),
                    native_list.join("`, `"),
                ),
                celebrate: false,
            };
        }
        return SlashCommandOutcome::HandledLocally {
            markdown_reply: render_unknown_command_suggestions(&cmd, ctx),
            celebrate: false,
        };
    }

    match cmd.as_str() {
        "status" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_status_markdown(ctx),
            celebrate: false,
        },
        "context" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_context_markdown(ctx),
            celebrate: false,
        },
        "cost" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_cost_markdown(ctx),
            celebrate: false,
        },
        "doctor" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_doctor_markdown(ctx),
            celebrate: false,
        },
        "todos" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_todos_markdown(ctx),
            celebrate: false,
        },
        "todo" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: render_todos_markdown(ctx),
                    celebrate: false,
                }
            } else {
                SlashCommandOutcome::AddTodo(args.to_string())
            }
        }
        "learn" => handle_learn_command(trimmed, args, ctx, &memory_bank_db_path()),
        "memory" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_memory_markdown(args, ctx, &memory_bank_db_path()),
            celebrate: false,
        },
        "init" => handle_init_command(ctx),
        "mcp" | "tools" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_mcp_tools_markdown(ctx),
            celebrate: false,
        },
        "skills" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_skills_markdown(ctx),
            celebrate: false,
        },
        "stats" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_stats_markdown(ctx),
            celebrate: false,
        },
        "model" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: render_models_markdown(ctx),
                    celebrate: false,
                }
            } else {
                SlashCommandOutcome::SwitchModel(args.to_string())
            }
        }
        "models" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_models_markdown(ctx),
            celebrate: false,
        },
        "thinking" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: format!(
                        "### {} Reasoning Effort\n\n\
                         - **Current:** `{}`\n\
                         - **Usage:** `/thinking <off|minimal|low|medium|high|max>`\n\n\
                         Live-switches thinking effort on the active OMP/Pi RPC worker.",
                        provider_display_name(ctx.provider),
                        ctx.effort
                    ),
                    celebrate: false,
                }
            } else {
                SlashCommandOutcome::SwitchEffort(args.to_string())
            }
        }
        "share" | "undo" => {
            if ctx.has_ready_cli {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: format!(
                        "`/{cmd}` requires a ready **{}** CLI installation to execute natively.",
                        provider_display_name(ctx.provider)
                    ),
                    celebrate: false,
                }
            }
        }
        "compact" | "compress" => SlashCommandOutcome::CompactThread,
        "clear" => SlashCommandOutcome::ClearThread,
        "diff" => SlashCommandOutcome::OpenDiffReview,
        "run" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: "Usage: `/run <command>` — executes a shell command in the workspace."
                        .to_string(),
                    celebrate: false,
                }
            } else {
                SlashCommandOutcome::RunShell(args.to_string())
            }
        }
        "review" => handle_review_command(args, ctx),
        "approvals" => handle_approvals_command(args, ctx),
        "plan" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: "Usage: `/plan <task>` — drafts a step-by-step architecture & implementation plan before editing code."
                        .to_string(),
                    celebrate: false,
                }
            } else if ctx.has_ready_cli && matches!(ctx.provider, AgentProviderKind::AntigravityCli) {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::RewritePromptForAgent(format!(
                    "Create a crisp, concrete step-by-step implementation plan BEFORE making any file edits.\n\
                     Include: (1) scope & affected files, (2) data/type contracts, (3) ordered steps, (4) edge cases & verification commands.\n\n\
                     Task:\n{args}"
                ))
            }
        }
        "goal" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: "Usage: `/goal <task>` — runs an autonomous plan -> implement -> verify loop until the goal is complete."
                        .to_string(),
                    celebrate: false,
                }
            } else if ctx.has_ready_cli && matches!(ctx.provider, AgentProviderKind::AntigravityCli) {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::RewritePromptForAgent(format!(
                    "Autonomous Goal Mode: accomplish the following objective end-to-end without stopping at partial drafts.\n\
                     1. Inspect the relevant code and break the work into verifiable milestones.\n\
                     2. Implement each milestone cleanly.\n\
                     3. Run build/test verification after changes and fix every warning or failure.\n\
                     4. Report concrete verification evidence when complete.\n\n\
                     Goal:\n{args}"
                ))
            }
        }
        "boost" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: "Usage: `/boost <task>` — performs deep multi-perspective design, edge-case audit, and rigorous verification."
                        .to_string(),
                    celebrate: false,
                }
            } else if ctx.has_ready_cli && matches!(ctx.provider, AgentProviderKind::AntigravityCli) {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::RewritePromptForAgent(format!(
                    "Deep Boost Mode: apply thorough engineering rigor from multiple perspectives (correctness, performance, security, maintainability).\n\
                     Analyze hidden edge cases, compare alternatives briefly, execute the strongest solution, and verify with concrete checks.\n\n\
                     Task:\n{args}"
                ))
            }
        }
        "grill-me" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: "Usage: `/grill-me <topic>` — interactive architecture & design interview before coding."
                        .to_string(),
                    celebrate: false,
                }
            } else if ctx.has_ready_cli && matches!(ctx.provider, AgentProviderKind::AntigravityCli) {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::RewritePromptForAgent(format!(
                    "Interview me relentlessly about every aspect of this plan/design until we reach shared alignment. \
                     Walk down each branch of the decision tree, resolve ambiguities one at a time, and provide your recommended answer for each question.\n\n\
                     Topic:\n{args}"
                ))
            }
        }
        "explain" | "fix" | "tests" => {
            if args.is_empty() {
                SlashCommandOutcome::HandledLocally {
                    markdown_reply: format!("Usage: `/{cmd} <target>` — GitHub Copilot native action."),
                    celebrate: false,
                }
            } else if ctx.has_ready_cli && matches!(ctx.provider, AgentProviderKind::GitHubCopilotCli) {
                SlashCommandOutcome::ForwardToAgentCli(trimmed.to_string())
            } else {
                SlashCommandOutcome::RewritePromptForAgent(format!("Copilot /{cmd}: {args}"))
            }
        }
        "pr-comments" => {
            let target = if args.is_empty() {
                "the current branch's open pull request".to_string()
            } else {
                format!("PR {args}")
            };
            SlashCommandOutcome::RewritePromptForAgent(format!(
                "Fetch and inspect all unresolved review comments for {target}. \
                 Summarize each comment, verify whether the feedback is technically valid in the current code, \
                 propose or apply fixes, and run verification checks."
            ))
        }
        "help" => SlashCommandOutcome::HandledLocally {
            markdown_reply: render_help_markdown(ctx),
            celebrate: false,
        },
        _ => SlashCommandOutcome::NotASlashCommand,
    }
}

/// Filters and prioritizes globally discovered skills matching the active `AgentProviderKind`.
///
/// Provider-specific skills are returned first, followed by shared/project skills (`shared`,
/// `project`, `nakroth`, `global`).
pub fn filter_global_skills_for_provider<'a>(
    provider: &AgentProviderKind,
    skills: &'a [DiscoveredGlobalSkill],
) -> Vec<&'a DiscoveredGlobalSkill> {
    let mut primary: Vec<&'a DiscoveredGlobalSkill> = Vec::new();
    let mut shared: Vec<&'a DiscoveredGlobalSkill> = Vec::new();

    for skill in skills {
        let src = skill.source_agent.trim().to_ascii_lowercase();
        if is_provider_primary_skill_source(provider, &src) {
            primary.push(skill);
        } else if is_shared_skill_source(&src) {
            shared.push(skill);
        }
    }

    primary.extend(shared);
    primary
}

/// Loads up to 15 persisted rules from `%APPDATA%\Nakroth\agent_memory.sqlite` and formats a
/// compact `<persisted_user_memories>...</persisted_user_memories>` prompt prefix.
pub fn load_memory_bank_prompt_prefix() -> Option<String> {
    load_memory_bank_prompt_prefix_from(&memory_bank_db_path())
}

/// Loads up to 15 persisted rules from a specific SQLite Memory Bank path.
pub fn load_memory_bank_prompt_prefix_from(db_path: &Path) -> Option<String> {
    if !db_path.exists() {
        return None;
    }
    let bank = AgentMemoryBank::open(db_path).ok()?;
    let records = bank.recall("", 15).ok()?;
    if records.is_empty() {
        return None;
    }

    let mut out = String::from("<persisted_user_memories>\n");
    for rec in records {
        let rule = rec.rule_text.replace('\n', " ");
        out.push_str(&format!("- [{}] ({}) {}\n", rec.category, rec.scope, rule));
    }
    out.push_str("</persisted_user_memories>");
    Some(out)
}

/// Persists a `/learn` rule into a specific SQLite Memory Bank path, creating parent directories if needed.
pub fn save_memory_rule_at(
    db_path: &Path,
    scope: &str,
    raw_cmd: &str,
) -> anyhow::Result<MemoryRecord> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bank = AgentMemoryBank::open(db_path)?;
    bank.learn_from_command(scope, raw_cmd)
}

/// Extracts the first non-empty fenced ` ```mermaid ` code block from Markdown text.
pub fn extract_mermaid_block(md: &str) -> Option<String> {
    for (lang, body) in extract_fenced_blocks(md) {
        if lang.eq_ignore_ascii_case("mermaid") {
            let trimmed = body.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Extracts the first fenced ` ```ui-design ` / ` ```nakroth-ui ` (or UI Designer JSON) code block
/// from Markdown text for 1-click loading into UI Designer Studio.
pub fn extract_ui_design_json_block(md: &str) -> Option<String> {
    let blocks = extract_fenced_blocks(md);

    // Pass 1: explicit UI design fence tags (`ui-design`, `nakroth-ui`, `ui-json`)
    for (lang, body) in &blocks {
        let tag = lang.to_ascii_lowercase();
        if matches!(tag.as_str(), "ui-design" | "nakroth-ui" | "ui-json") {
            let trimmed = body.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    // Pass 2: generic `json` fence that parses as a UI designer document
    for (lang, body) in &blocks {
        if lang.eq_ignore_ascii_case("json") {
            let trimmed = body.trim();
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if looks_like_ui_design_json(&val) {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    None
}

fn looks_like_ui_design_json(val: &serde_json::Value) -> bool {
    let Some(obj) = val.as_object() else {
        return false;
    };
    let has_nodes = obj.get("nodes").and_then(|v| v.as_array()).is_some()
        || obj.get("components").and_then(|v| v.as_array()).is_some();
    let has_ui_meta = obj.contains_key("canvas_width")
        || obj.contains_key("canvas_height")
        || obj.contains_key("artboard")
        || obj.contains_key("theme")
        || obj.contains_key("title");
    has_nodes && has_ui_meta
}

fn extract_fenced_blocks(md: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut fence_char = '`';
    let mut fence_len = 0usize;
    let mut current_lang = String::new();
    let mut current_body = String::new();

    for line in md.lines() {
        let trimmed = line.trim_start();
        if !in_fence {
            if let Some((ch, len, info)) = parse_fence_open(trimmed) {
                in_fence = true;
                fence_char = ch;
                fence_len = len;
                current_lang = info
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches('{')
                    .trim_matches('}')
                    .to_string();
                current_body.clear();
            }
        } else if is_fence_close(trimmed, fence_char, fence_len) {
            blocks.push((current_lang.clone(), current_body.clone()));
            in_fence = false;
            current_lang.clear();
            current_body.clear();
        } else {
            if !current_body.is_empty() {
                current_body.push('\n');
            }
            current_body.push_str(line);
        }
    }

    blocks
}

fn parse_fence_open(trimmed_line: &str) -> Option<(char, usize, &str)> {
    let first = trimmed_line.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed_line.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return None;
    }
    let rest = trimmed_line[count..].trim();
    if first == '`' && rest.contains('`') {
        return None;
    }
    Some((first, count, rest))
}

fn is_fence_close(trimmed_line: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed_line
        .chars()
        .take_while(|&c| c == fence_char)
        .count();
    count >= min_len && trimmed_line[count..].trim().is_empty()
}

fn is_provider_primary_skill_source(provider: &AgentProviderKind, src_lower: &str) -> bool {
    match provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => {
            src_lower.contains("claude") || src_lower.contains("anthropic")
        }
        AgentProviderKind::CodexCli | AgentProviderKind::NativeOpenAi => {
            src_lower.contains("codex") || src_lower.contains("openai")
        }
        AgentProviderKind::GeminiCli | AgentProviderKind::NativeGemini => {
            src_lower.contains("gemini")
        }
        AgentProviderKind::AntigravityCli => {
            src_lower.contains("antigravity")
                || src_lower.contains("agy")
                || src_lower.contains("gemini")
        }
        AgentProviderKind::OpenCodeCli => src_lower.contains("opencode"),
        AgentProviderKind::HermesCli => src_lower.contains("hermes"),
        AgentProviderKind::OmpCli => src_lower.contains("omp"),
        AgentProviderKind::GitHubCopilotCli => {
            src_lower.contains("copilot") || src_lower.contains("github")
        }
        AgentProviderKind::CursorAgentCli => src_lower.contains("cursor"),
        AgentProviderKind::DshTuiCli => src_lower.contains("dsh"),
        other => {
            let key = agent_key_for_provider(other);
            !key.is_empty() && key != "custom" && src_lower.contains(key)
        }
    }
}

fn is_shared_skill_source(src_lower: &str) -> bool {
    matches!(
        src_lower,
        "shared" | "project" | "nakroth" | "global" | "universal" | "common"
    ) || src_lower.contains("shared")
}

fn provider_display_name(provider: &AgentProviderKind) -> String {
    match provider {
        AgentProviderKind::ClaudeCodeCli => "Claude Code".to_string(),
        AgentProviderKind::AntigravityCli => "Google Antigravity".to_string(),
        AgentProviderKind::CodexCli => "Codex CLI".to_string(),
        AgentProviderKind::OpenCodeCli => "OpenCode".to_string(),
        AgentProviderKind::GitHubCopilotCli => "GitHub Copilot".to_string(),
        AgentProviderKind::HermesCli => "Hermes".to_string(),
        AgentProviderKind::OmpCli => "OMP".to_string(),
        AgentProviderKind::PiCli => "Pi".to_string(),
        AgentProviderKind::GeminiCli => "Gemini CLI".to_string(),
        AgentProviderKind::QwenCodeCli => "Qwen Code".to_string(),
        AgentProviderKind::KimiCli => "Kimi CLI".to_string(),
        AgentProviderKind::GrokCli => "Grok CLI".to_string(),
        AgentProviderKind::GooseCli => "Goose".to_string(),
        AgentProviderKind::AiderCli => "Aider".to_string(),
        AgentProviderKind::CursorAgentCli => "Cursor Agent".to_string(),
        AgentProviderKind::DshTuiCli => "DSH TUI".to_string(),
        AgentProviderKind::CustomAcpCommand { name, .. } => format!("Custom ({name})"),
        AgentProviderKind::NativeAnthropic => "Native Anthropic".to_string(),
        AgentProviderKind::NativeOpenAi => "Native OpenAI".to_string(),
        AgentProviderKind::NativeGemini => "Native Gemini".to_string(),
        AgentProviderKind::NativeDeepSeek => "Native DeepSeek".to_string(),
        AgentProviderKind::NativeOllamaLocal => "Ollama Local".to_string(),
        AgentProviderKind::NativeCustomOpenAiCompatible { base_url } => {
            format!("OpenAI-Compatible ({base_url})")
        }
    }
}

fn policy_display_name(policy: AgentPermissionPolicy) -> &'static str {
    match policy {
        AgentPermissionPolicy::AskOnWriteAndExec => "Ask / Manual",
        AgentPermissionPolicy::AcceptEdits => "Accept Edits",
        AgentPermissionPolicy::ReadOnlyPlan => "Read-Only Plan",
        AgentPermissionPolicy::Auto => "Auto",
        AgentPermissionPolicy::BypassPermissions => "Bypass Permissions (Full)",
    }
}

fn count_memory_bank_rules(db_path: &Path) -> usize {
    if !db_path.exists() {
        return 0;
    }
    AgentMemoryBank::open(db_path)
        .and_then(|bank| bank.recall("", 500))
        .map(|rows| rows.len())
        .unwrap_or(0)
}

fn render_models_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let agent = provider_display_name(ctx.provider);
    let mut out = format!(
        "### {agent} — Models\n\n\
         - **Active Model:** `{}`\n\
         - **Effort:** `{}`\n\n",
        ctx.model, ctx.effort
    );
    if ctx.available_models.is_empty() {
        out.push_str("_No cached model list yet — use `/model <model-id>` to switch directly._");
    } else {
        out.push_str("#### Available Models\n");
        for m in ctx.available_models.iter().take(24) {
            let marker = if m.eq_ignore_ascii_case(ctx.model) {
                " **(active)**"
            } else {
                ""
            };
            out.push_str(&format!("- `{m}`{marker}\n"));
        }
        out.push_str("\nRun `/model <model-id>` to switch immediately.");
    }
    out
}

fn render_status_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let session_id = ctx
        .thread
        .external_session_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&ctx.thread.id);
    let used = ctx.thread.meter.used_tokens;
    let max = ctx.thread.meter.max_tokens;
    let pct = ctx.thread.meter.ratio() * 100.0;
    let active_mcp = ctx.mcp_servers.iter().filter(|(_, on)| *on).count();
    let total_mcp = ctx.mcp_servers.len();
    let provider_global_skills =
        filter_global_skills_for_provider(ctx.provider, ctx.discovered_global_skills);
    let memory_count = count_memory_bank_rules(&memory_bank_db_path());
    let agent_name = provider_display_name(ctx.provider);
    let runtime_mode = match ctx.provider {
        AgentProviderKind::CodexCli => "Codex CLI (`codex exec --json` · `~/.codex/config.toml`)",
        AgentProviderKind::ClaudeCodeCli => "Claude Code (`claude --output-format stream-json` · `CLAUDE.md`)",
        AgentProviderKind::AntigravityCli => "Antigravity ACP (`agy acp --stdio`)",
        AgentProviderKind::OmpCli | AgentProviderKind::PiCli => "OMP/Pi Warm RPC (`--mode rpc`)",
        AgentProviderKind::OpenCodeCli => "OpenCode CLI (`opencode run --format json`)",
        AgentProviderKind::GeminiCli => "Gemini CLI (`gemini --output-format stream-json`)",
        _ => if ctx.has_ready_cli { "Local CLI Connector" } else { "Direct API / BYOK" },
    };

    format!(
        "### {agent_name} — Live Status\n\n\
         | Metric | Value |\n\
         | :--- | :--- |\n\
         | **Active Agent** | {agent_name} |\n\
         | **Runtime Driver** | {runtime_mode} |\n\
         | **Model** | `{}` |\n\
         | **Permission Policy** | {} |\n\
         | **Effort** | {} |\n\
         | **Session ID** | `{}` |\n\
         | **Project Path** | `{}` |\n\
         | **Git Branch** | `{}` |\n\
         | **Context Tokens** | {} / {} ({:.1}%) |\n\
         | **RAM Usage** | {} |\n\
         | **Active MCP Servers** | {} / {} active |\n\
         | **Active Skills** | {} project + {} matching global ({} total) |\n\
         | **Memory Bank** | {} saved rules |\n\
         | **AI Todos** | {} items |\n\
         | **Computer Use** | {} |",
        ctx.model,
        policy_display_name(ctx.policy),
        ctx.effort,
        session_id,
        ctx.project_path.display(),
        if ctx.git_branch.is_empty() {
            "detached / none"
        } else {
            ctx.git_branch
        },
        format_compact_tokens(used),
        format_compact_tokens(max),
        pct,
        if ctx.ram_label.is_empty() {
            "n/a"
        } else {
            ctx.ram_label
        },
        active_mcp,
        total_mcp,
        ctx.loaded_skills.len(),
        provider_global_skills.len(),
        ctx.discovered_global_skills.len(),
        memory_count,
        ctx.todo_count,
        if ctx.computer_use_allowed {
            "Allowed"
        } else {
            "Disabled"
        },
    )
}

fn render_ascii_progress_bar(ratio: f32, width: usize) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = ((clamped * width as f32).round() as usize).min(width);
    let empty = width.saturating_sub(filled);
    format!("[{}{}]", "#".repeat(filled), "-".repeat(empty))
}

fn count_transcript_stats(thread: &AgentThread) -> (usize, usize, usize, usize, u64, u64) {
    let mut user_msgs = 0usize;
    let mut assistant_msgs = 0usize;
    let mut thinking_blocks = 0usize;
    let mut tool_calls = 0usize;
    let mut approx_in_chars = 0u64;
    let mut approx_out_chars = 0u64;

    for block in &thread.blocks {
        match block {
            TranscriptBlock::UserBubble { text, .. } => {
                user_msgs += 1;
                approx_in_chars += text.len() as u64;
            }
            TranscriptBlock::AssistantMarkdown { text, .. } => {
                assistant_msgs += 1;
                approx_out_chars += text.len() as u64;
            }
            TranscriptBlock::Thinking { text, .. } => {
                thinking_blocks += 1;
                approx_out_chars += text.len() as u64;
            }
            TranscriptBlock::ToolCard {
                summary,
                full_output,
                ..
            } => {
                tool_calls += 1;
                approx_in_chars += (summary.len() + full_output.len()) as u64;
            }
            _ => {}
        }
    }
    (
        user_msgs,
        assistant_msgs,
        thinking_blocks,
        tool_calls,
        approx_in_chars,
        approx_out_chars,
    )
}

fn render_context_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let used = ctx.thread.meter.used_tokens;
    let max = ctx.thread.meter.max_tokens;
    let remaining = max.saturating_sub(used);
    let ratio = ctx.thread.meter.ratio();
    let pct = ratio * 100.0;
    let bar = render_ascii_progress_bar(ratio, 24);
    let (user_msgs, assistant_msgs, thinking_blocks, tool_calls, _, _) =
        count_transcript_stats(ctx.thread);

    let advice = if ratio >= ctx.thread.meter.auto_compact_threshold {
        "> **Warning:** Context usage is above auto-compact threshold. Run `/compact` now to prevent truncation."
    } else if ratio >= 0.65 {
        "> **Tip:** Context is filling up. Run `/compact` soon to keep responses sharp and fast."
    } else {
        "> **Tip:** Context is healthy. You can run `/compact` anytime to summarize older turns."
    };

    format!(
        "### Context Window Usage\n\n\
         `{bar}` **{pct:.1}%** (`{}` / `{}`)\n\n\
         - **Used Tokens:** `{used}` ({})\n\
         - **Remaining Budget:** `{remaining}` ({})\n\
         - **Max Window:** `{max}` ({})\n\
         - **Transcript Breakdown:** {user_msgs} user, {assistant_msgs} assistant, {thinking_blocks} thinking, {tool_calls} tool calls\n\
         - **Pending Attachments:** {}\n\n\
         {advice}",
        format_compact_tokens(used),
        format_compact_tokens(max),
        format_compact_tokens(used),
        format_compact_tokens(remaining),
        format_compact_tokens(max),
        ctx.thread.attachments.len(),
    )
}

fn estimate_token_split(thread: &AgentThread) -> (u64, u64, u64) {
    let (_, _, _, _, in_chars, out_chars) = count_transcript_stats(thread);
    let total_used = thread.meter.used_tokens;
    if total_used == 0 {
        let est_in = in_chars / 4;
        let est_out = out_chars / 4;
        return (est_in, est_out, 0);
    }

    let char_sum = (in_chars + out_chars).max(1);
    let out_share = ((out_chars as f64 / char_sum as f64).clamp(0.15, 0.55) * total_used as f64)
        .round() as u64;
    let output_tokens = out_share.min(total_used);
    let input_tokens = total_used.saturating_sub(output_tokens);
    let cached_tokens = if thread.blocks.len() > 2 {
        (input_tokens as f64 * 0.45).round() as u64
    } else {
        0
    };
    (input_tokens, output_tokens, cached_tokens)
}

fn model_rates_per_million(provider: &AgentProviderKind, model: &str) -> (f64, f64, f64) {
    let m = model.to_ascii_lowercase();
    if matches!(provider, AgentProviderKind::NativeOllamaLocal) {
        return (0.0, 0.0, 0.0);
    }
    if m.contains("opus") {
        (15.0, 75.0, 1.5)
    } else if m.contains("haiku") || m.contains("flash") || m.contains("mini") {
        (0.8, 4.0, 0.08)
    } else if m.contains("gemini") {
        (1.25, 10.0, 0.31)
    } else if m.contains("codex") || m.contains("gpt-5") || m.contains("o3") {
        (2.5, 10.0, 0.625)
    } else if m.contains("deepseek") {
        (0.27, 1.10, 0.07)
    } else {
        // Default Claude Sonnet-class pricing
        (3.0, 15.0, 0.30)
    }
}

fn render_cost_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let (input_tokens, output_tokens, cached_tokens) = estimate_token_split(ctx.thread);
    let uncached_input = input_tokens.saturating_sub(cached_tokens);
    let (in_rate, out_rate, cache_rate) = model_rates_per_million(ctx.provider, ctx.model);

    let input_usd = (uncached_input as f64 / 1_000_000.0) * in_rate;
    let cache_usd = (cached_tokens as f64 / 1_000_000.0) * cache_rate;
    let output_usd = (output_tokens as f64 / 1_000_000.0) * out_rate;
    let total_usd = input_usd + cache_usd + output_usd;

    format!(
        "### Session Cost & Token Summary\n\n\
         | Category | Tokens | Est. Cost (USD) |\n\
         | :--- | ---: | ---: |\n\
         | Input (uncached) | {} | ${:.4} |\n\
         | Input (cached est.) | {} | ${:.4} |\n\
         | Output | {} | ${:.4} |\n\
         | **Total** | **{}** | **${:.4}** |\n\n\
         - **Provider / Model:** {} (`{}`)\n\
         - **Tip:** Run `/compact` to compress older context and lower per-turn input token cost.",
        format_compact_tokens(uncached_input),
        input_usd,
        format_compact_tokens(cached_tokens),
        cache_usd,
        format_compact_tokens(output_tokens),
        output_usd,
        format_compact_tokens(input_tokens + output_tokens),
        total_usd,
        provider_display_name(ctx.provider),
        ctx.model,
    )
}

fn render_doctor_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let mut out = String::from("### Nakroth Workspace Doctor\n\n");

    // 1. Environment conflict warning
    let has_auth_token = std::env::var("ANTHROPIC_AUTH_TOKEN")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let has_api_key = std::env::var("ANTHROPIC_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if has_auth_token && has_api_key {
        out.push_str(
            "> **WARNING — Auth Conflict:** Both `ANTHROPIC_AUTH_TOKEN` and `ANTHROPIC_API_KEY` are set in your OS environment! \
             Unset one of them so Claude Code / Anthropic requests do not collide.\n\n",
        );
    }

    // 2. CLI Connectors
    let ready_count = ctx
        .cli_connectors
        .iter()
        .filter(|(_, st)| matches!(st, ReadinessStatus::Ready(_)))
        .count();
    out.push_str(&format!(
        "#### CLI Connectors ({ready_count}/{} ready)\n",
        ctx.cli_connectors.len()
    ));
    if ctx.cli_connectors.is_empty() {
        out.push_str("- No CLI connectors probed yet.\n");
    } else {
        for (spec, status) in ctx.cli_connectors {
            match status {
                ReadinessStatus::Ready(path) => {
                    out.push_str(&format!(
                        "- `[READY]` **{}** (`{}`) — `{}`\n",
                        spec.display_name,
                        spec.binary_name,
                        path.display()
                    ));
                }
                ReadinessStatus::NeedsLogin(path) => {
                    out.push_str(&format!(
                        "- `[LOGIN]` **{}** (`{}`) — found at `{}`, sign-in required\n",
                        spec.display_name,
                        spec.binary_name,
                        path.display()
                    ));
                }
                ReadinessStatus::Misconfigured(reason) => {
                    out.push_str(&format!(
                        "- `[WARN]` **{}** (`{}`) — {reason}\n",
                        spec.display_name, spec.binary_name
                    ));
                }
                ReadinessStatus::NotInstalled => {
                    out.push_str(&format!(
                        "- `[MISSING]` **{}** (`{}`) — install: `{}`\n",
                        spec.display_name, spec.binary_name, spec.install_command
                    ));
                }
            }
        }
    }

    // 3. MCP Servers
    let active_mcp = ctx.mcp_servers.iter().filter(|(_, on)| *on).count();
    out.push_str(&format!(
        "\n#### MCP Servers ({active_mcp}/{} active)\n",
        ctx.mcp_servers.len()
    ));
    if ctx.mcp_servers.is_empty() {
        out.push_str("- No external MCP servers configured.\n");
    } else {
        for (name, enabled) in &ctx.mcp_servers {
            let badge = if *enabled { "[ON]" } else { "[OFF]" };
            out.push_str(&format!("- `{badge}` `{name}`\n"));
        }
    }

    // 4. Skills & Memory Bank
    let matching_global = filter_global_skills_for_provider(ctx.provider, ctx.discovered_global_skills);
    let mem_count = count_memory_bank_rules(&memory_bank_db_path());
    out.push_str(&format!(
        "\n#### Skills, Git & Memory\n\
         - **Project Skills:** {}\n\
         - **Global Skills ({}):** {} matching / {} total\n\
         - **Memory Bank Rules:** {} (`{}`)\n\
         - **Computer Use:** {}\n",
        ctx.loaded_skills.len(),
        provider_display_name(ctx.provider),
        matching_global.len(),
        ctx.discovered_global_skills.len(),
        mem_count,
        memory_bank_db_path().display(),
        if ctx.computer_use_allowed {
            "Allowed"
        } else {
            "Disabled"
        },
    ));

    // 5. Git status summary
    let git_summary = probe_git_status_summary(ctx.project_path, ctx.git_branch);
    out.push_str(&format!("- **Git Status:** {git_summary}\n"));

    out
}

fn probe_git_status_summary(project_path: &Path, branch: &str) -> String {
    let branch_label = if branch.is_empty() { "unknown" } else { branch };
    let output = crate::hidden_command("git")
        .args(["status", "--porcelain"])
        .current_dir(project_path)
        .output();

    match output {
        Ok(res) if res.status.success() => {
            let text = String::from_utf8_lossy(&res.stdout);
            let changed = text.lines().filter(|l| !l.trim().is_empty()).count();
            if changed == 0 {
                format!("branch `{branch_label}` — clean working tree")
            } else {
                format!("branch `{branch_label}` — {changed} modified/untracked path(s)")
            }
        }
        _ => format!("branch `{branch_label}` (git status unavailable)"),
    }
}

fn is_status_token(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "completed"
            | "done"
            | "in_progress"
            | "in-progress"
            | "active"
            | "running"
            | "pending"
            | "todo"
            | "open"
            | "blocked"
            | "failed"
            | "error"
            | "urgent"
    )
}

fn todo_status_badge(status: &str) -> &'static str {
    match status.trim().to_ascii_lowercase().as_str() {
        "completed" | "done" => "[x]",
        "in_progress" | "in-progress" | "active" | "running" => "[~]",
        "blocked" | "failed" | "error" | "urgent" => "[!]",
        _ => "[ ]",
    }
}

fn render_todos_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    if ctx.todo_items.is_empty() {
        return format!(
            "### AI Todos Board ({})\n\nNo todo items yet. Add one with `/todo <task>`.",
            ctx.todo_count
        );
    }

    let mut out = format!("### AI Todos Board ({})\n\n", ctx.todo_items.len());
    for (idx, (a, b)) in ctx.todo_items.iter().enumerate() {
        let (content, status) = if is_status_token(a) && !is_status_token(b) {
            (b.as_str(), a.as_str())
        } else {
            (a.as_str(), b.as_str())
        };
        let badge = todo_status_badge(status);
        out.push_str(&format!("{}. `{badge}` {} _({})_\n", idx + 1, content, status));
    }
    out
}

fn project_scope_name(project_path: &Path) -> String {
    project_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "global".to_string())
}

fn handle_learn_command(
    raw_cmd: &str,
    args: &str,
    ctx: &SlashContextSnapshot<'_>,
    db_path: &Path,
) -> SlashCommandOutcome {
    if args.is_empty() {
        return SlashCommandOutcome::HandledLocally {
            markdown_reply: "Usage: `/learn [category:] <rule>`\n\n\
                             Examples:\n\
                             - `/learn Always use PowerShell ; instead of && on Windows`\n\
                             - `/learn rust: Prefer anyhow::Result for crate errors`"
                .to_string(),
            celebrate: false,
        };
    }

    let scope = project_scope_name(ctx.project_path);
    match save_memory_rule_at(db_path, &scope, raw_cmd) {
        Ok(rec) => SlashCommandOutcome::HandledLocally {
            markdown_reply: format!(
                "### Saved to Memory Bank\n\n\
                 - **Rule:** {}\n\
                 - **Category:** `{}`\n\
                 - **Scope:** `{}`\n\
                 - **ID:** `{}`\n\
                 - **Database:** `{}`\n\n\
                 This rule will be auto-injected into future agent prompts.",
                rec.rule_text,
                rec.category,
                rec.scope,
                rec.id,
                db_path.display()
            ),
            celebrate: true,
        },
        Err(err) => SlashCommandOutcome::HandledLocally {
            markdown_reply: format!("Failed to save rule to Memory Bank: `{err}`"),
            celebrate: false,
        },
    }
}

fn render_memory_markdown(args: &str, ctx: &SlashContextSnapshot<'_>, db_path: &Path) -> String {
    let mut out = String::from("### Agent Memory & Project Instructions\n\n");

    if let Some(id_to_forget) = args.strip_prefix("forget ").map(str::trim) {
        if !id_to_forget.is_empty() && db_path.exists() {
            match AgentMemoryBank::open(db_path).and_then(|b| b.forget(id_to_forget)) {
                Ok(n) if n > 0 => {
                    out.push_str(&format!("Removed memory rule `{id_to_forget}`.\n\n"));
                }
                Ok(_) => {
                    out.push_str(&format!("No memory rule found matching ID `{id_to_forget}`.\n\n"));
                }
                Err(e) => {
                    out.push_str(&format!("Failed to forget memory rule: `{e}`\n\n"));
                }
            }
        }
    }

    let filter = if args.starts_with("forget ") { "" } else { args };
    let records = if db_path.exists() {
        AgentMemoryBank::open(db_path)
            .and_then(|b| b.recall(filter, 30))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    out.push_str(&format!(
        "#### SQLite Memory Bank ({} rule{})\n",
        records.len(),
        if records.len() == 1 { "" } else { "s" }
    ));
    if records.is_empty() {
        out.push_str("- No persisted rules found. Save one with `/learn <rule>`.\n");
    } else {
        for rec in &records {
            let short_id: String = rec.id.chars().take(8).collect();
            out.push_str(&format!(
                "- `[{}]` **({})** {} — `{short_id}`\n",
                rec.category, rec.scope, rec.rule_text
            ));
        }
    }

    // Preview CLAUDE.md and AGENTS.md if present in project root
    for filename in ["CLAUDE.md", "AGENTS.md"] {
        let p = ctx.project_path.join(filename);
        if let Ok(content) = fs::read_to_string(&p) {
            let lines: Vec<&str> = content.lines().collect();
            let preview: String = lines.iter().take(20).copied().collect::<Vec<_>>().join("\n");
            let more = if lines.len() > 20 {
                format!("\n... ({} more lines)", lines.len() - 20)
            } else {
                String::new()
            };
            out.push_str(&format!(
                "\n#### `{filename}` (`{}` — {} lines)\n```markdown\n{}{}\n```\n",
                p.display(),
                lines.len(),
                preview,
                more
            ));
        }
    }

    out
}

fn handle_init_command(ctx: &SlashContextSnapshot<'_>) -> SlashCommandOutcome {
    let filename = match ctx.provider {
        AgentProviderKind::ClaudeCodeCli | AgentProviderKind::NativeAnthropic => "CLAUDE.md",
        _ => "AGENTS.md",
    };
    let target = ctx.project_path.join(filename);
    if target.exists() {
        let line_count = fs::read_to_string(&target)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        return SlashCommandOutcome::HandledLocally {
            markdown_reply: format!(
                "### `{filename}` Already Exists\n\n\
                 - **Path:** `{}`\n\
                 - **Lines:** {line_count}\n\n\
                 Run `/memory` to preview its contents.",
                target.display()
            ),
            celebrate: false,
        };
    }

    let project_name = project_scope_name(ctx.project_path);
    let branch = if ctx.git_branch.is_empty() {
        "main"
    } else {
        ctx.git_branch
    };
    let template = format!(
        "# {project_name} — Agent Instructions\n\n\
         ## Workspace Overview\n\
         - **Project Root:** `{}`\n\
         - **Default Branch:** `{branch}`\n\n\
         ## Coding Standards\n\
         - Keep edits minimal, focused, and well-typed.\n\
         - Avoid introducing new dependencies without checking existing workspace crates/packages.\n\
         - Run the narrowest relevant build/test command after every change.\n\n\
         ## Verification Commands\n\
         - Add your project build, lint, and test commands here.\n",
        ctx.project_path.display()
    );

    match fs::write(&target, template) {
        Ok(()) => SlashCommandOutcome::HandledLocally {
            markdown_reply: format!(
                "### Created `{filename}`\n\n\
                 Starter agent instructions written to `{}`.",
                target.display()
            ),
            celebrate: true,
        },
        Err(err) => SlashCommandOutcome::HandledLocally {
            markdown_reply: format!("Failed to create `{}`: `{err}`", target.display()),
            celebrate: false,
        },
    }
}

fn render_mcp_tools_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let active_count = ctx.mcp_servers.iter().filter(|(_, on)| *on).count();
    let mut out = format!(
        "### MCP Servers & Active Tools\n\n\
         #### Configured MCP Servers ({active_count}/{} active)\n",
        ctx.mcp_servers.len()
    );
    if ctx.mcp_servers.is_empty() {
        out.push_str("- No external MCP servers registered.\n");
    } else {
        for (name, enabled) in &ctx.mcp_servers {
            let state = if *enabled { "Active" } else { "Disabled" };
            let badge = if *enabled { "[ON]" } else { "[OFF]" };
            out.push_str(&format!("- `{badge}` **{name}** — {state}\n"));
        }
    }

    let cu_badge = if ctx.computer_use_allowed {
        "[ON]"
    } else {
        "[OFF]"
    };
    let cu_state = if ctx.computer_use_allowed {
        "Enabled"
    } else {
        "Disabled"
    };

    out.push_str(&format!(
        "\n#### Built-in Nakroth Tools\n\
         - `[ON]` **Workspace File & Search** — read, edit, ripgrep search, file explorer index\n\
         - `[ON]` **Git & Diff Review** — status, diff, worktree inspection, hunk review\n\
         - `[ON]` **Integrated Terminal Runner** — `/run` PowerShell/shell execution\n\
         - `[ON]` **Studio Bridges** — Mermaid Diagram Studio & UI Designer Studio\n\
         - `[ON]` **Memory Bank & Todos** — SQLite `/learn`, `/memory`, and AI Todo Board\n\
         - `{cu_badge}` **Computer Use** — {cu_state} (desktop screenshot, pointer & keyboard automation)\n"
    ));

    out
}

fn render_skills_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let matching_global =
        filter_global_skills_for_provider(ctx.provider, ctx.discovered_global_skills);
    let mut out = format!(
        "### Active Skills for {}\n\n\
         #### Project Skills ({})\n",
        provider_display_name(ctx.provider),
        ctx.loaded_skills.len()
    );

    if ctx.loaded_skills.is_empty() {
        out.push_str("- No project-local skills discovered.\n");
    } else {
        for (name, desc) in &ctx.loaded_skills {
            out.push_str(&format!("- `/{name}` — {desc}\n"));
        }
    }

    out.push_str(&format!(
        "\n#### Provider-Matching Global Skills ({} shown of {} total)\n",
        matching_global.len(),
        ctx.discovered_global_skills.len()
    ));
    if matching_global.is_empty() {
        out.push_str("- No matching global skills discovered for this provider.\n");
    } else {
        for sk in matching_global.iter().take(40) {
            out.push_str(&format!(
                "- `/{}` — {} _({})_\n",
                sk.name, sk.description, sk.source_agent
            ));
        }
        if matching_global.len() > 40 {
            out.push_str(&format!(
                "- _...and {} more matching skills_\n",
                matching_global.len() - 40
            ));
        }
    }

    out
}

fn render_stats_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let (user_msgs, assistant_msgs, thinking_blocks, tool_calls, _, _) =
        count_transcript_stats(ctx.thread);
    let (in_tok, out_tok, cache_tok) = estimate_token_split(ctx.thread);
    let (in_rate, out_rate, cache_rate) = model_rates_per_million(ctx.provider, ctx.model);
    let est_usd = (in_tok.saturating_sub(cache_tok) as f64 / 1_000_000.0) * in_rate
        + (cache_tok as f64 / 1_000_000.0) * cache_rate
        + (out_tok as f64 / 1_000_000.0) * out_rate;

    let elapsed_label = if ctx.thread.started_at_epoch_secs > 0 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(ctx.thread.started_at_epoch_secs);
        let secs = now.saturating_sub(ctx.thread.started_at_epoch_secs);
        if secs < 60 {
            format!("{secs}s")
        } else if secs < 3600 {
            format!("{}m {}s", secs / 60, secs % 60)
        } else {
            format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
        }
    } else {
        "n/a".to_string()
    };

    format!(
        "### Session Statistics\n\n\
         | Stat | Value |\n\
         | :--- | :--- |\n\
         | **Agent** | {} (`{}`) |\n\
         | **Session Duration** | {elapsed_label} |\n\
         | **Messages** | {user_msgs} user / {assistant_msgs} assistant |\n\
         | **Thinking / Tool Calls** | {thinking_blocks} thinking / {tool_calls} tool calls |\n\
         | **Context Meter** | {} ({:.1}%) |\n\
         | **Est. Session Cost** | ${est_usd:.4} |\n\
         | **RAM** | {} |",
        provider_display_name(ctx.provider),
        ctx.model,
        ctx.thread.meter.format_ratio_label(),
        ctx.thread.meter.ratio() * 100.0,
        if ctx.ram_label.is_empty() {
            "n/a"
        } else {
            ctx.ram_label
        },
    )
}

fn handle_review_command(args: &str, ctx: &SlashContextSnapshot<'_>) -> SlashCommandOutcome {
    let unstaged = run_git_diff(ctx.project_path, &["diff", "--no-color"]);
    let staged = run_git_diff(ctx.project_path, &["diff", "--cached", "--no-color"]);

    let combined = match (unstaged, staged) {
        (Some(u), Some(s)) => format!("### Unstaged Diff\n{u}\n\n### Staged Diff\n{s}"),
        (Some(u), None) => u,
        (None, Some(s)) => format!("### Staged Diff\n{s}"),
        (None, None) => {
            return SlashCommandOutcome::HandledLocally {
                markdown_reply: format!(
                    "### Git Working Tree Clean\n\nNo staged or unstaged diff found in `{}` (branch `{}`).",
                    ctx.project_path.display(),
                    ctx.git_branch
                ),
                celebrate: false,
            };
        }
    };

    const MAX_DIFF_CHARS: usize = 24_000;
    let diff_body = if combined.len() > MAX_DIFF_CHARS {
        let mut end = MAX_DIFF_CHARS;
        while end > 0 && !combined.is_char_boundary(end) {
            end -= 1;
        }
        format!(
            "{}\n\n[... diff truncated at {} bytes ...]",
            &combined[..end],
            end
        )
    } else {
        combined
    };

    let focus_line = if args.is_empty() {
        String::new()
    } else {
        format!("\nAdditional review focus: {args}\n")
    };

    SlashCommandOutcome::RewritePromptForAgent(format!(
        "Perform a concise, high-signal code review of the current git diff below.\n\
         Report concrete bugs, regressions, security issues, missing edge cases, and suggested fixes with file/line references.{focus_line}\n\
         ```diff\n{diff_body}\n```"
    ))
}

fn run_git_diff(project_path: &Path, args: &[&str]) -> Option<String> {
    let output = crate::hidden_command("git")
        .args(args)
        .current_dir(project_path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn handle_approvals_command(args: &str, ctx: &SlashContextSnapshot<'_>) -> SlashCommandOutcome {
    let normalized = args.trim().to_ascii_lowercase();
    let parsed = match normalized.as_str() {
        "auto" => Some(AgentPermissionPolicy::Auto),
        "ask" | "manual" | "default" | "prompt" => Some(AgentPermissionPolicy::AskOnWriteAndExec),
        "accept" | "accept-edits" | "acceptedits" | "edits" => {
            Some(AgentPermissionPolicy::AcceptEdits)
        }
        "plan" | "read-only" | "readonly" | "ro" => Some(AgentPermissionPolicy::ReadOnlyPlan),
        "full" | "bypass" | "bypass-permissions" | "full-auto" | "yolo" => {
            Some(AgentPermissionPolicy::BypassPermissions)
        }
        _ => None,
    };

    match parsed {
        Some(policy) => SlashCommandOutcome::SwitchApprovalPolicy(policy),
        None => SlashCommandOutcome::HandledLocally {
            markdown_reply: format!(
                "### Approval Policy\n\n\
                 - **Current:** {}\n\
                 - **Usage:** `/approvals <auto|ask|accept|plan|read-only|full>`",
                policy_display_name(ctx.policy)
            ),
            celebrate: false,
        },
    }
}

fn commands_for_provider(provider: &AgentProviderKind) -> Vec<SlashCatalogItem> {
    catalog_for_provider(provider)
}

fn render_help_markdown(ctx: &SlashContextSnapshot<'_>) -> String {
    let cmds = commands_for_provider(ctx.provider);
    let provider_skills =
        filter_global_skills_for_provider(ctx.provider, ctx.discovered_global_skills);

    let mut out = format!(
        "### Slash Commands — {}\n\n\
         | Command | Description |\n\
         | :--- | :--- |\n",
        provider_display_name(ctx.provider)
    );
    for c in &cmds {
        out.push_str(&format!("| `{}` | {} |\n", c.usage, c.description));
    }
    out.push_str(&format!(
        "\n_Plus {} project skills and {} matching global skills (run `/skills` to inspect)._",
        ctx.loaded_skills.len(),
        provider_skills.len()
    ));
    out
}

fn matches_registered_skill(cmd_lower: &str, ctx: &SlashContextSnapshot<'_>) -> bool {
    ctx.loaded_skills
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(cmd_lower))
        || ctx
            .discovered_global_skills
            .iter()
            .any(|sk| sk.name.eq_ignore_ascii_case(cmd_lower))
}

fn render_unknown_command_suggestions(cmd_lower: &str, ctx: &SlashContextSnapshot<'_>) -> String {
    let catalog = commands_for_provider(ctx.provider);
    let mut scored: Vec<(u8, usize, String, String)> = Vec::new();

    for entry in &catalog {
        if let Some((rank, dist)) = suggestion_score(cmd_lower, entry.name) {
            scored.push((
                rank,
                dist,
                entry.usage.to_string(),
                entry.description.to_string(),
            ));
        }
    }

    for (name, desc) in &ctx.loaded_skills {
        let lower = name.to_ascii_lowercase();
        if let Some((rank, dist)) = suggestion_score(cmd_lower, &lower) {
            scored.push((rank + 1, dist, format!("/{name}"), format!("{desc} (project)")));
        }
    }

    for sk in filter_global_skills_for_provider(ctx.provider, ctx.discovered_global_skills) {
        let lower = sk.name.to_ascii_lowercase();
        if let Some((rank, dist)) = suggestion_score(cmd_lower, &lower) {
            scored.push((
                rank + 2,
                dist,
                format!("/{}", sk.name),
                format!("{} ({})", sk.description, sk.source_agent),
            ));
        }
    }

    scored.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    scored.dedup_by(|a, b| a.2 == b.2);

    let mut out = format!(
        "### Unknown Command `/{cmd_lower}`\n\n\
         Blocked locally (0ms) so it won't waste an AI turn.\n"
    );

    if scored.is_empty() {
        out.push_str("\nNo close command matches found. Run `/help` to see all available commands.");
    } else {
        out.push_str("\nDid you mean:\n");
        for (_, _, usage, desc) in scored.into_iter().take(5) {
            out.push_str(&format!("- `{usage}` — {desc}\n"));
        }
        out.push_str("\nRun `/help` for the full list of commands.");
    }

    out
}

fn suggestion_score(query: &str, candidate: &str) -> Option<(u8, usize)> {
    if candidate.starts_with(query) {
        return Some((0, candidate.len().saturating_sub(query.len())));
    }
    if candidate.contains(query) || (query.len() >= 3 && query.starts_with(candidate)) {
        return Some((1, candidate.len().abs_diff(query.len())));
    }
    let dist = levenshtein(query, candidate);
    let max_dist = if query.len() <= 3 { 1 } else { 2 };
    if dist <= max_dist {
        Some((2, dist))
    } else {
        None
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_skill(name: &str, source_agent: &str) -> DiscoveredGlobalSkill {
        DiscoveredGlobalSkill {
            name: name.to_string(),
            description: format!("Skill {name}"),
            source_agent: source_agent.to_string(),
            display_path: format!("~/.skills/{name}"),
            full_path: PathBuf::from(format!("/tmp/{name}/SKILL.md")),
        }
    }

    fn sample_connector(
        kind: AgentProviderKind,
        name: &str,
        bin: &str,
    ) -> CliConnectorSpec {
        CliConnectorSpec {
            kind,
            display_name: name.to_string(),
            binary_name: bin.to_string(),
            icon_asset: String::new(),
            default_args: Vec::new(),
            default_models: Vec::new(),
            install_command: format!("npm install -g {bin}"),
        }
    }

    fn sample_snapshot<'a>(
        thread: &'a AgentThread,
        provider: &'a AgentProviderKind,
        project_path: &'a Path,
        global_skills: &'a [DiscoveredGlobalSkill],
        connectors: &'a [(CliConnectorSpec, ReadinessStatus)],
    ) -> SlashContextSnapshot<'a> {
        SlashContextSnapshot {
            thread,
            provider,
            model: "claude-sonnet-4-6",
            policy: AgentPermissionPolicy::Auto,
            effort: "High",
            project_path,
            git_branch: "main",
            ram_label: "142 MB",
            todo_count: 2,
            todo_items: vec![
                ("Ship slash commands".into(), "in_progress".into()),
                ("Write unit tests".into(), "completed".into()),
            ],
            mcp_servers: vec![("context-mode".into(), true), ("playwright".into(), false)],
            loaded_skills: vec![("project-lint".into(), "Lint project crate".into())],
            discovered_global_skills: global_skills,
            cli_connectors: connectors,
            computer_use_allowed: true,
            has_ready_cli: true,
            available_models: vec!["claude-sonnet-4-6".into(), "gpt-5.4".into()],
        }
    }

    #[test]
    fn status_renders_live_workspace_and_agent_table() {
        let mut thread = AgentThread::new("t-1", "Slash Test", "Nakroth");
        thread.meter.used_tokens = 25_000;
        thread.meter.max_tokens = 200_000;
        thread.external_session_id = Some("sess-99".into());

        let provider = AgentProviderKind::ClaudeCodeCli;
        let skills = vec![
            sample_skill("claude-refactor", "Claude Code"),
            sample_skill("shared-review", "shared"),
            sample_skill("codex-only", "Codex"),
        ];
        let connectors = vec![];
        let dir = std::env::temp_dir();
        let ctx = sample_snapshot(&thread, &provider, &dir, &skills, &connectors);

        let outcome = try_execute_slash_command("/status", &ctx);
        match outcome {
            SlashCommandOutcome::HandledLocally {
                markdown_reply,
                celebrate,
            } => {
                assert!(!celebrate);
                assert!(markdown_reply.contains("Claude Code"));
                assert!(markdown_reply.contains("claude-sonnet-4-6"));
                assert!(markdown_reply.contains("sess-99"));
                assert!(markdown_reply.contains("25k / 200k (12.5%)"));
                assert!(markdown_reply.contains("1 / 2 active"));
                assert!(markdown_reply.contains("1 project + 2 matching global"));
            }
            other => panic!("expected HandledLocally for /status, got {other:?}"),
        }
    }

    #[test]
    fn doctor_reports_connectors_mcp_and_skills() {
        let thread = AgentThread::new("t-2", "Doctor Test", "Nakroth");
        let provider = AgentProviderKind::ClaudeCodeCli;
        let skills = vec![sample_skill("claude-fix", "Claude Code")];
        let connectors = vec![
            (
                sample_connector(AgentProviderKind::ClaudeCodeCli, "Claude Code", "claude"),
                ReadinessStatus::Ready(PathBuf::from("C:\\bin\\claude.exe")),
            ),
            (
                sample_connector(AgentProviderKind::CodexCli, "Codex CLI", "codex"),
                ReadinessStatus::NotInstalled,
            ),
        ];
        let dir = std::env::temp_dir();
        let ctx = sample_snapshot(&thread, &provider, &dir, &skills, &connectors);

        let outcome = try_execute_slash_command("/doctor", &ctx);
        match outcome {
            SlashCommandOutcome::HandledLocally { markdown_reply, .. } => {
                assert!(markdown_reply.contains("CLI Connectors (1/2 ready)"));
                assert!(markdown_reply.contains("[READY]"));
                assert!(markdown_reply.contains("[MISSING]"));
                assert!(markdown_reply.contains("context-mode"));
                assert!(markdown_reply.contains("playwright"));
            }
            other => panic!("expected HandledLocally for /doctor, got {other:?}"),
        }
    }

    #[test]
    fn typo_detector_suggests_status_and_stats_instantly() {
        let thread = AgentThread::new("t-3", "Typo Test", "Nakroth");
        let provider = AgentProviderKind::ClaudeCodeCli;
        let skills = vec![sample_skill("custom-skill", "Claude Code")];
        let connectors = vec![];
        let dir = std::env::temp_dir();
        let ctx = sample_snapshot(&thread, &provider, &dir, &skills, &connectors);

        match try_execute_slash_command("/st", &ctx) {
            SlashCommandOutcome::HandledLocally {
                markdown_reply,
                celebrate,
            } => {
                assert!(!celebrate);
                assert!(markdown_reply.contains("Unknown Command `/st`"));
                assert!(markdown_reply.contains("/status"));
                assert!(markdown_reply.contains("/stats"));
            }
            other => panic!("expected HandledLocally for /st, got {other:?}"),
        }

        // Registered skills pass through to the agent rather than triggering typo block
        assert_eq!(
            try_execute_slash_command("/custom-skill run now", &ctx),
            SlashCommandOutcome::NotASlashCommand
        );
    }

    #[test]
    fn learn_persists_to_sqlite_and_formats_prompt_prefix() {
        let unique = format!(
            "nakroth_slash_mem_test_{}.sqlite",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let db_path = std::env::temp_dir().join(unique);
        let _ = fs::remove_file(&db_path);

        let thread = AgentThread::new("t-4", "Learn Test", "Nakroth");
        let provider = AgentProviderKind::ClaudeCodeCli;
        let skills = vec![];
        let connectors = vec![];
        let dir = std::env::temp_dir();
        let ctx = sample_snapshot(&thread, &provider, &dir, &skills, &connectors);

        let outcome = handle_learn_command(
            "/learn rust: Never use unwrap in production handlers",
            "rust: Never use unwrap in production handlers",
            &ctx,
            &db_path,
        );
        match outcome {
            SlashCommandOutcome::HandledLocally {
                markdown_reply,
                celebrate,
            } => {
                assert!(celebrate);
                assert!(markdown_reply.contains("Saved to Memory Bank"));
                assert!(markdown_reply.contains("rust"));
                assert!(markdown_reply.contains("Never use unwrap in production handlers"));
            }
            other => panic!("expected HandledLocally for /learn, got {other:?}"),
        }

        let prefix = load_memory_bank_prompt_prefix_from(&db_path)
            .expect("persisted memory prefix should load");
        assert!(prefix.starts_with("<persisted_user_memories>"));
        assert!(prefix.contains("[rust]"));
        assert!(prefix.contains("Never use unwrap in production handlers"));
        assert!(prefix.ends_with("</persisted_user_memories>"));

        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn filter_global_skills_prioritizes_active_provider_and_shared() {
        let skills = vec![
            sample_skill("shared-git", "shared"),
            sample_skill("claude-debug", "Claude Code"),
            sample_skill("codex-bench", "Codex"),
            sample_skill("gemini-vision", "Gemini"),
            sample_skill("agy-swarm", "Antigravity"),
            sample_skill("opencode-edit", "opencode"),
        ];

        let claude_names: Vec<&str> =
            filter_global_skills_for_provider(&AgentProviderKind::ClaudeCodeCli, &skills)
                .into_iter()
                .map(|s| s.name.as_str())
                .collect();
        assert_eq!(claude_names, vec!["claude-debug", "shared-git"]);

        let codex_names: Vec<&str> =
            filter_global_skills_for_provider(&AgentProviderKind::CodexCli, &skills)
                .into_iter()
                .map(|s| s.name.as_str())
                .collect();
        assert_eq!(codex_names, vec!["codex-bench", "shared-git"]);

        let agy_names: Vec<&str> =
            filter_global_skills_for_provider(&AgentProviderKind::AntigravityCli, &skills)
                .into_iter()
                .map(|s| s.name.as_str())
                .collect();
        assert_eq!(agy_names, vec!["gemini-vision", "agy-swarm", "shared-git"]);

        let opencode_names: Vec<&str> =
            filter_global_skills_for_provider(&AgentProviderKind::OpenCodeCli, &skills)
                .into_iter()
                .map(|s| s.name.as_str())
                .collect();
        assert_eq!(opencode_names, vec!["opencode-edit", "shared-git"]);
    }

    #[test]
    fn extracts_mermaid_and_ui_design_blocks_from_markdown() {
        let md = r#"
Here is the architecture diagram:

```mermaid
flowchart TD
    A[User] --> B[Slash Router]
```

And the UI layout:

```ui-design
{
  "title": "Dashboard",
  "canvas_width": 1280,
  "nodes": [{ "id": "n1", "kind": "card" }]
}
```
"#;

        let mermaid = extract_mermaid_block(md).expect("mermaid block should extract");
        assert!(mermaid.starts_with("flowchart TD"));
        assert!(mermaid.contains("A[User] --> B[Slash Router]"));

        let ui = extract_ui_design_json_block(md).expect("ui-design block should extract");
        assert!(ui.contains("\"Dashboard\""));
        assert!(ui.contains("\"nodes\""));

        let generic_json_md = "```json\n{\"hello\": \"world\"}\n```";
        assert_eq!(extract_ui_design_json_block(generic_json_md), None);

        let nakroth_ui_md = "```nakroth-ui\n{\"nodes\": []}\n```";
        assert_eq!(
            extract_ui_design_json_block(nakroth_ui_md).as_deref(),
            Some("{\"nodes\": []}")
        );
    }

    #[test]
    fn per_agent_slash_catalog_and_dispatch_are_strictly_distinct() {
        let thread = AgentThread::new("t-5", "Per-Agent Slash Test", "Nakroth");
        let dir = std::env::temp_dir();
        let skills = vec![];
        let connectors = vec![];

        // 1. Codex CLI: supports /diff, /approvals, /model; rejects Claude-only /pr-comments & Agy-only /goal
        let codex_p = AgentProviderKind::CodexCli;
        let codex_ctx = sample_snapshot(&thread, &codex_p, &dir, &skills, &connectors);
        assert_eq!(try_execute_slash_command("/diff", &codex_ctx), SlashCommandOutcome::OpenDiffReview);
        assert_eq!(
            try_execute_slash_command("/model gpt-5.4", &codex_ctx),
            SlashCommandOutcome::SwitchModel("gpt-5.4".into())
        );
        match try_execute_slash_command("/goal ship it", &codex_ctx) {
            SlashCommandOutcome::HandledLocally { markdown_reply, .. } => {
                assert!(markdown_reply.contains("not a command for **Codex CLI**"));
                assert!(markdown_reply.contains("/approvals"));
            }
            other => panic!("expected Codex to reject Agy /goal, got {other:?}"),
        }

        // 2. Claude Code: supports /cost, /context, /doctor, /pr-comments; rejects Codex-only /approvals
        let claude_p = AgentProviderKind::ClaudeCodeCli;
        let claude_ctx = sample_snapshot(&thread, &claude_p, &dir, &skills, &connectors);
        match try_execute_slash_command("/approvals full", &claude_ctx) {
            SlashCommandOutcome::HandledLocally { markdown_reply, .. } => {
                assert!(markdown_reply.contains("not a command for **Claude Code**"));
            }
            other => panic!("expected Claude to reject Codex /approvals, got {other:?}"),
        }

        // 3. Antigravity: forwards /goal, /boost, /grill-me natively to CLI when ready
        let agy_p = AgentProviderKind::AntigravityCli;
        let agy_ctx = sample_snapshot(&thread, &agy_p, &dir, &skills, &connectors);
        assert_eq!(
            try_execute_slash_command("/goal build feature", &agy_ctx),
            SlashCommandOutcome::ForwardToAgentCli("/goal build feature".into())
        );
        assert_eq!(
            try_execute_slash_command("/grill-me auth flow", &agy_ctx),
            SlashCommandOutcome::ForwardToAgentCli("/grill-me auth flow".into())
        );

        // 4. OMP / Pi: live-switches /model and /thinking
        let omp_p = AgentProviderKind::OmpCli;
        let omp_ctx = sample_snapshot(&thread, &omp_p, &dir, &skills, &connectors);
        assert_eq!(
            try_execute_slash_command("/thinking high", &omp_ctx),
            SlashCommandOutcome::SwitchEffort("high".into())
        );

        // 5. OpenCode: forwards /share and /undo natively to CLI
        let oc_p = AgentProviderKind::OpenCodeCli;
        let oc_ctx = sample_snapshot(&thread, &oc_p, &dir, &skills, &connectors);
        assert_eq!(
            try_execute_slash_command("/share", &oc_ctx),
            SlashCommandOutcome::ForwardToAgentCli("/share".into())
        );
        assert_eq!(
            try_execute_slash_command("/undo", &oc_ctx),
            SlashCommandOutcome::ForwardToAgentCli("/undo".into())
        );
    }
}
