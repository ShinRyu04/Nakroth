use acp_client::{parse_acp_jsonl_line, probe_cli_readiness, AcpStreamEvent, ReadinessStatus};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ============================================================================
// 0. Pure-Rust OS Process Tree Guard (Windows Job Object / Unix Drop Cleanup)
// ============================================================================

/// Owns a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
/// When dropped or closed, the OS kernel immediately terminates the assigned child
/// and its entire subprocess tree (Node/Bun/MCP servers), guaranteeing zero zombies.
pub struct ProcessTreeGuard {
    #[cfg(windows)]
    job_handle: isize,
}

#[cfg(windows)]
mod win_job {
    use std::ffi::c_void;

    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[repr(C)]
    #[derive(Default)]
    pub struct JobObjectBasicLimitInformation {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct IoCounters {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct JobObjectExtendedLimitInformation {
        pub basic_limit_information: JobObjectBasicLimitInformation,
        pub io_info: IoCounters,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }

    unsafe extern "system" {
        pub fn CreateJobObjectW(lp_job_attributes: *mut c_void, lp_name: *const u16) -> isize;
        pub fn SetInformationJobObject(
            h_job: isize,
            job_object_information_class: u32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        pub fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
        pub fn CloseHandle(h_object: isize) -> i32;
    }
}

impl ProcessTreeGuard {
    pub fn attach(child: &Child) -> Option<Self> {
        #[cfg(windows)]
        unsafe {
            let job = win_job::CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job == 0 {
                return None;
            }
            let mut info = win_job::JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = win_job::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = win_job::SetInformationJobObject(
                job,
                win_job::JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&info as *const win_job::JobObjectExtendedLimitInformation).cast(),
                std::mem::size_of::<win_job::JobObjectExtendedLimitInformation>() as u32,
            );
            if ok == 0 {
                let _ = win_job::CloseHandle(job);
                return None;
            }
            let proc_handle = child.as_raw_handle() as isize;
            if win_job::AssignProcessToJobObject(job, proc_handle) == 0 {
                let _ = win_job::CloseHandle(job);
                return None;
            }
            Some(Self { job_handle: job })
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Some(Self {})
        }
    }
}

impl Drop for ProcessTreeGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if self.job_handle != 0 {
                let _ = win_job::CloseHandle(self.job_handle);
                self.job_handle = 0;
            }
        }
    }
}

// ============================================================================
// 0b. Pure-Rust Streaming `<think>...</think>` Parser (BYOK / DeepSeek / Qwen)
// ============================================================================

/// Stateful streaming parser that extracts `<think>...</think>` (and `<thought>...</thought>`)
/// reasoning blocks cleanly even when tags are split across arbitrary SSE chunks.
#[derive(Debug, Default)]
pub struct ThinkTagStreamParser {
    in_think: bool,
    carry: String,
    close_tag: &'static str,
}

impl ThinkTagStreamParser {
    pub fn new() -> Self {
        Self {
            in_think: false,
            carry: String::new(),
            close_tag: "</think>",
        }
    }

    /// Feeds one incoming text chunk and returns `(thinking_delta, visible_text_delta)`.
    pub fn push(&mut self, chunk: &str) -> (String, String) {
        if chunk.is_empty() {
            return (String::new(), String::new());
        }
        self.carry.push_str(chunk);
        let mut thinking_out = String::new();
        let mut visible_out = String::new();

        loop {
            if !self.in_think {
                let lower = self.carry.to_ascii_lowercase();
                let open_think = lower.find("<think>");
                let open_thought = lower.find("<thought>");
                let next_open = match (open_think, open_thought) {
                    (Some(a), Some(b)) => {
                        if a <= b {
                            Some((a, 7usize, "</think>"))
                        } else {
                            Some((b, 9usize, "</thought>"))
                        }
                    }
                    (Some(a), None) => Some((a, 7usize, "</think>")),
                    (None, Some(b)) => Some((b, 9usize, "</thought>")),
                    (None, None) => None,
                };
                if let Some((pos, len, close_tag)) = next_open {
                    visible_out.push_str(&self.carry[..pos]);
                    self.carry.drain(..pos + len);
                    self.in_think = true;
                    self.close_tag = close_tag;
                    continue;
                }
                // Keep trailing potential partial tag prefix (up to "<thought" = 8 bytes)
                let keep = Self::trailing_tag_prefix_len(&self.carry, &["<think>", "<thought>"]);
                let mut emit_len = self.carry.len().saturating_sub(keep);
                while emit_len > 0 && !self.carry.is_char_boundary(emit_len) {
                    emit_len -= 1;
                }
                if emit_len > 0 {
                    visible_out.push_str(&self.carry[..emit_len]);
                    self.carry.drain(..emit_len);
                }
                break;
            } else {
                let lower = self.carry.to_ascii_lowercase();
                if let Some(pos) = lower.find(self.close_tag) {
                    thinking_out.push_str(&self.carry[..pos]);
                    self.carry.drain(..pos + self.close_tag.len());
                    self.in_think = false;
                    continue;
                }
                let keep = Self::trailing_tag_prefix_len(&self.carry, &[self.close_tag]);
                let mut emit_len = self.carry.len().saturating_sub(keep);
                while emit_len > 0 && !self.carry.is_char_boundary(emit_len) {
                    emit_len -= 1;
                }
                if emit_len > 0 {
                    thinking_out.push_str(&self.carry[..emit_len]);
                    self.carry.drain(..emit_len);
                }
                break;
            }
        }

        (thinking_out, visible_out)
    }

    /// Flushes any buffered trailing bytes at end-of-stream.
    pub fn finish(&mut self) -> (String, String) {
        if self.carry.is_empty() {
            return (String::new(), String::new());
        }
        let rest = std::mem::take(&mut self.carry);
        if self.in_think {
            (rest, String::new())
        } else {
            (String::new(), rest)
        }
    }

    fn trailing_tag_prefix_len(buf: &str, tags: &[&str]) -> usize {
        let lower = buf.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let mut best = 0usize;
        for tag in tags {
            let max_check = (tag.len().saturating_sub(1)).min(bytes.len());
            for len in (1..=max_check).rev() {
                if bytes.ends_with(&tag.as_bytes()[..len]) {
                    best = best.max(len);
                    break;
                }
            }
        }
        best
    }
}

/// Normalizes an OMP profile name using Kybern's `omp_profile.rs` rules:
/// trims whitespace, treats `"default"` or empty as `None` (default profile),
/// and rejects invalid path-traversal characters.
pub fn normalize_omp_profile(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !trimmed.contains("..")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Returns `true` when an `omp` / Bun stderr line is minified source-excerpt or internal
/// stacktrace spam (`113316 | });`, `at async ... (B:/~BUN/...)`, `errno: -4094`).
pub fn is_bun_stacktrace_noise(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() {
        return true;
    }
    if l.contains("B:/~BUN/") || l.contains("B:\\~BUN\\") {
        return true;
    }
    if l.starts_with("at ") && (l.contains("(~BUN") || l.contains("(B:/") || l.contains("native:")) {
        return true;
    }
    if l.starts_with("syscall:") || l.starts_with("errno:") || l.starts_with("path:") || l == "^" {
        return true;
    }
    // Minified Bun source excerpt lines like `113316 | });` or `113321 | ue = await Bun.file(ce).json();`
    if let Some((left, _)) = l.split_once('|') {
        let digits = left.trim();
        if !digits.is_empty() && digits.len() <= 8 && digits.chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    false
}

/// Detects transient SQLite lock contention in OpenCode CLI (`database is locked` / `SQLITE_BUSY`).
pub fn is_sqlite_locked_error(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    lower.contains("database is locked") || lower.contains("sqlite_busy")
}

const MAX_BYOK_READ_BYTES: usize = 64 * 1024;
const MAX_BYOK_CMD_OUTPUT_BYTES: usize = 256 * 1024;

// ============================================================================
// 1. Cached CLI Path Resolver
// ============================================================================

static CLI_PATH_CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();

fn cli_path_cache() -> &'static Mutex<HashMap<String, Option<PathBuf>>> {
    CLI_PATH_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Resolves a CLI binary path via `acp_client::probe_cli_readiness` once per binary name
/// and caches the result in memory for 0ms lookups on subsequent turns.
pub fn resolve_cli_path_cached(bin: &str) -> Option<PathBuf> {
    let key = bin.trim();
    if key.is_empty() {
        return None;
    }

    if let Ok(guard) = cli_path_cache().lock() {
        if let Some(cached) = guard.get(key) {
            return cached.clone();
        }
    }

    let resolved = match probe_cli_readiness(key) {
        ReadinessStatus::Ready(path) | ReadinessStatus::NeedsLogin(path) => Some(path),
        ReadinessStatus::NotInstalled | ReadinessStatus::Misconfigured(_) => {
            if key == "dsh-tui" {
                match probe_cli_readiness("dst") {
                    ReadinessStatus::Ready(path) | ReadinessStatus::NeedsLogin(path) => Some(path),
                    _ => None,
                }
            } else {
                None
            }
        }
    };

    if let Ok(mut guard) = cli_path_cache().lock() {
        guard.insert(key.to_string(), resolved.clone());
    }

    resolved
}

/// Clears the cached CLI binary paths (e.g. after installing or updating a CLI tool).
pub fn clear_cli_path_cache() {
    if let Some(cache) = CLI_PATH_CACHE.get() {
        if let Ok(mut guard) = cache.lock() {
            guard.clear();
        }
    }
}

// ============================================================================
// 2. Persistent Claude Stream-JSON Worker
// ============================================================================

/// Builds a command for invoking an external CLI binary on Windows or Unix without flashing a console window.
/// Properly handles `.ps1` (via `powershell.exe -File`) and `.cmd`/`.bat` (via `cmd.exe /C`) on Windows.
pub fn build_cli_command(bin_path: &Path) -> Command {
    #[cfg(windows)]
    {
        let ext = bin_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // PowerShell -File binds Codex's trailing stdin marker as a parameter name.
        let codex_entry = bin_path.parent()
            .filter(|_| matches!(ext.as_str(), "ps1" | "cmd" | "bat" | ""))
            .filter(|_| bin_path.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("codex")))
            .map(|dir| (dir.join("node.exe"), dir.join("node_modules/@openai/codex/bin/codex.js")))
            .filter(|(_, entry)| entry.is_file());
        let mut cmd = if let Some((local_node, entry)) = codex_entry {
            let node = if local_node.is_file() { local_node } else {
                resolve_cli_path_cached("node.exe").unwrap_or_else(|| PathBuf::from("node.exe"))
            };
            let mut command = Command::new(node);
            command.arg(entry);
            command
        } else if ext == "ps1" {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            c.arg(bin_path);
            c
        } else if ext == "cmd" || ext == "bat" {
            let mut c = Command::new("cmd.exe");
            c.arg("/C");
            c.arg(bin_path);
            c
        } else {
            Command::new(bin_path)
        };
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Some((url, tok)) = computer_use::active_bridge_endpoint() {
            cmd.env("NAKROTH_COMPUTER_USE_URL", url);
            cmd.env("NAKROTH_COMPUTER_USE_TOKEN", tok);
        }
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(bin_path);
        if let Some((url, tok)) = computer_use::active_bridge_endpoint() {
            cmd.env("NAKROTH_COMPUTER_USE_URL", url);
            cmd.env("NAKROTH_COMPUTER_USE_TOKEN", tok);
        }
        cmd
    }
}

/// Cleans UI-decorated model strings (e.g. `gpt-6.2-astra (codex config)`,
/// `agentrouter/gpt-6.1-sol:low (role:default)`, or `foo · Provider`)
/// into the raw CLI `--model` argument, returning `None` for Default placeholders.
pub fn sanitize_cli_model_arg(model: Option<&str>) -> Option<String> {
    let raw = model?.trim();
    if raw.is_empty()
        || raw.eq_ignore_ascii_case("default")
        || raw.starts_with("Default (")
    {
        return None;
    }
    let without_dot = raw.split(" · ").next().unwrap_or(raw).trim();
    let without_paren = without_dot.split(" (").next().unwrap_or(without_dot).trim();
    if without_paren.is_empty() || without_paren.eq_ignore_ascii_case("default") {
        None
    } else {
        Some(without_paren.to_string())
    }
}

/// Formats one Claude Code `--input-format stream-json` NDJSON user message line (including trailing `\n`).
pub fn format_stream_json_user_message(prompt: &str) -> String {
    let payload = serde_json::json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": [
                {
                    "type": "text",
                    "text": prompt,
                }
            ]
        }
    });
    let mut line = payload.to_string();
    line.push('\n');
    line
}

/// Computes `(effort_env, max_thinking_tokens_env)` following strict effort & thinking hygiene:
/// - Never forces `MAX_THINKING_TOKENS=8000` on `default` or `low` effort.
/// - Only sets `CLAUDE_CODE_EFFORT_LEVEL` when an explicit non-default effort is chosen.
/// - Only sets `MAX_THINKING_TOKENS` for `high`, `xhigh`, or `max`.
fn resolve_effort_and_thinking_env(effort: &str) -> (Option<String>, Option<&'static str>) {
    let norm = effort.trim().to_ascii_lowercase();
    if norm.is_empty() || norm == "default" {
        return (None, None);
    }

    let thinking_tokens = match norm.as_str() {
        "high" => Some("16000"),
        "xhigh" | "max" => Some("31999"),
        _ => None,
    };

    (Some(norm), thinking_tokens)
}

/// Interactive tool-permission prompt received from Claude `--permission-prompt-tool stdio`
/// (`control_request{subtype:"can_use_tool"}`) or ACP JSON-RPC (`session/request_permission`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdioPermissionPrompt {
    pub request_id: String,
    pub tool_name: String,
    pub tool_input: String,
    pub protocol: PermissionProtocol,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionProtocol {
    ClaudeControl,
    AcpJsonRpc,
    AgyAcpJsonRpc,
    OmpConfirm,
    OmpSelect { default_option: String },
}

/// Parses an NDJSON line for interactive stdio permission prompts from Claude or ACP drivers.
pub fn parse_stdio_permission_request(line: &str) -> Option<StdioPermissionPrompt> {
    let val: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if val.get("type").and_then(|v| v.as_str()) == Some("control_request") {
        let req = val.get("request")?;
        if req.get("subtype").and_then(|v| v.as_str()) == Some("can_use_tool") {
            let request_id = val
                .get("request_id")
                .and_then(|v| v.as_str())
                .unwrap_or("perm-1")
                .to_string();
            let tool_name = req
                .get("tool_name")
                .and_then(|v| v.as_str())
                .unwrap_or("Tool")
                .to_string();
            let tool_input = req
                .get("input")
                .map(|v| v.to_string())
                .unwrap_or_default();
            return Some(StdioPermissionPrompt {
                request_id,
                tool_name,
                tool_input,
                protocol: PermissionProtocol::ClaudeControl,
            });
        }
    }
    if val.get("method").and_then(|v| v.as_str()) == Some("session/request_permission") {
        let request_id = val
            .get("id")
            .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
            .unwrap_or_else(|| "acp-1".into());
        let params = val.get("params").unwrap_or(&serde_json::Value::Null);
        let tool_name = params
            .get("toolCall")
            .and_then(|t| t.get("title").or_else(|| t.get("name")))
            .and_then(|v| v.as_str())
            .or_else(|| params.get("tool").and_then(|v| v.as_str()))
            .unwrap_or("ACP Tool")
            .to_string();
        let tool_input = params
            .get("toolCall")
            .and_then(|t| t.get("rawInput"))
            .map(|v| v.to_string())
            .unwrap_or_else(|| params.to_string());
        return Some(StdioPermissionPrompt {
            request_id,
            tool_name,
            tool_input,
            protocol: PermissionProtocol::AcpJsonRpc,
        });
    }
    None
}

/// Formats a Claude Code `control_response` NDJSON line answering a `can_use_tool` prompt.
pub fn format_claude_permission_response(request_id: &str, allow: bool) -> String {
    let behavior = if allow { "allow" } else { "deny" };
    let mut s = serde_json::json!({
        "type": "control_response",
        "response": {
            "subtype": "success",
            "request_id": request_id,
            "response": {
                "behavior": behavior,
                "message": if allow { "Approved in Nakroth" } else { "Denied by user in Nakroth" }
            }
        }
    })
    .to_string();
    s.push('\n');
    s
}

/// Formats an ACP JSON-RPC 2.0 response answering `session/request_permission`.
pub fn format_acp_permission_response(request_id: &str, allow: bool) -> String {
    let id_val = request_id
        .parse::<u64>()
        .map(serde_json::Value::from)
        .unwrap_or_else(|_| serde_json::Value::String(request_id.to_string()));
    let option_id = if allow { "allow_once" } else { "reject_once" };
    let mut s = serde_json::json!({
        "jsonrpc": "2.0",
        "id": id_val,
        "result": {
            "outcome": {
                "outcome": "selected",
                "optionId": option_id
            }
        }
    })
    .to_string();
    s.push('\n');
    s
}

/// Terminates and reaps a child process on a detached background thread so GPUI's UI thread
/// NEVER blocks on `child.wait()` (eliminates Windows `AppHangB1` freezes on kill/restart/drop).
fn reap_child_nonblocking(mut child: Child, tree_guard: Option<ProcessTreeGuard>) {
    thread::spawn(move || {
        drop(tree_guard);
        let _ = child.kill();
        let _ = child.wait();
    });
}

/// Coalesces adjacent `MessageDelta` / `ThinkingDelta` chunks inside a single per-frame drain
/// so bursty `--include-partial-messages` streams never choke GPUI's UI thread.
fn coalesce_stream_events(
    raw: Vec<Result<AcpStreamEvent, String>>,
) -> Vec<Result<AcpStreamEvent, String>> {
    let mut out: Vec<Result<AcpStreamEvent, String>> = Vec::with_capacity(raw.len());
    for item in raw {
        match (&mut out.last_mut(), item) {
            (
                Some(Ok(AcpStreamEvent::MessageDelta {
                    message_id: prev_id,
                    text_delta: prev_txt,
                })),
                Ok(AcpStreamEvent::MessageDelta {
                    message_id,
                    text_delta,
                }),
            ) if *prev_id == message_id => {
                prev_txt.push_str(&text_delta);
            }
            (
                Some(Ok(AcpStreamEvent::ThinkingDelta {
                    block_id: prev_id,
                    text_delta: prev_txt,
                    is_complete: prev_done,
                    duration_ms: prev_dur,
                })),
                Ok(AcpStreamEvent::ThinkingDelta {
                    block_id,
                    text_delta,
                    is_complete,
                    duration_ms,
                }),
            ) if *prev_id == block_id && !*prev_done => {
                prev_txt.push_str(&text_delta);
                if is_complete {
                    *prev_done = true;
                }
                if prev_dur.is_none() && duration_ms.is_some() {
                    *prev_dur = duration_ms;
                }
            }
            (_, other) => out.push(other),
        }
    }
    out
}

/// Long-lived Claude Code CLI worker speaking bidirectional NDJSON (`stream-json`).
pub struct PersistentClaudeWorker {
    child: Option<Child>,
    _tree_guard: Option<ProcessTreeGuard>,
    stdin_tx: Option<mpsc::Sender<String>>,
    rx: mpsc::Receiver<Result<AcpStreamEvent, String>>,
    perm_rx: mpsc::Receiver<StdioPermissionPrompt>,
    alive: Arc<AtomicBool>,
    last_activity_ms: Arc<AtomicU64>,
    pid: u32,
}

impl PersistentClaudeWorker {
    pub fn spawn(
        bin_path: &Path,
        cwd: &str,
        model: Option<&str>,
        perm_mode: &str,
        resume_sid: Option<&str>,
        effort: &str,
        custom_conn: Option<(&str, &str)>,
        disable_claudeai_connectors: bool,
        disabled_mcp_servers: &[String],
    ) -> Result<Self> {
        let mut cmd = build_cli_command(bin_path);
        cmd.args([
            "--print",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
        ]);

        if let Some(sid) = resume_sid.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.args(["--resume", sid]);
        }

        if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.args(["--model", m]);
        }

        let perm_trimmed = perm_mode.trim();
        if !perm_trimmed.is_empty() {
            cmd.args(["--permission-mode", perm_trimmed]);
            if perm_trimmed == "bypassPermissions" {
                cmd.arg("--allow-dangerously-skip-permissions");
            } else if perm_trimmed == "default" {
                cmd.args(["--permission-prompt-tool", "stdio"]);
            }
        }

        let cwd_trimmed = cwd.trim();
        if !cwd_trimmed.is_empty() && Path::new(cwd_trimmed).is_dir() {
            cmd.current_dir(cwd_trimmed);
        }

        // Kybern-inspired speed & process hygiene:
        // - Non-blocking MCP init prevents 5-15s wait before the first LLM request.
        // - Honest entrypoint avoids `sdk-cli` overhead.
        // - Strip NODE_OPTIONS so external inspector/preload flags never slow startup.
        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        cmd.env("CLAUDE_CODE_ENTRYPOINT", "nakroth");
        cmd.env_remove("NODE_OPTIONS");
        if !disabled_mcp_servers.is_empty() {
            cmd.env("NAKROTH_DISABLED_MCP_SERVERS", disabled_mcp_servers.join(","));
            let mut patterns = Vec::new();
            for srv in disabled_mcp_servers {
                let clean: String = srv
                    .trim()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                if !clean.is_empty() {
                    patterns.push(format!("mcp__{clean}__*"));
                }
            }
            if !patterns.is_empty() {
                cmd.arg("--disallowedTools");
                cmd.arg(patterns.join(","));
            }
        }
        // Nakroth preset.rs hygiene: prevent claude.ai remote connectors from injecting 100k+ tool tokens
        // when connectors are disabled in Settings.
        if disable_claudeai_connectors {
            cmd.env("ENABLE_CLAUDEAI_MCP_SERVERS", "false");
        }

        // Effort & Thinking Hygiene
        let (effort_env, thinking_tokens) = resolve_effort_and_thinking_env(effort);
        if let Some(level) = effort_env {
            cmd.env("CLAUDE_CODE_EFFORT_LEVEL", level);
        } else {
            cmd.env_remove("CLAUDE_CODE_EFFORT_LEVEL");
        }
        if let Some(budget) = thinking_tokens {
            cmd.env("MAX_THINKING_TOKENS", budget);
        } else {
            cmd.env_remove("MAX_THINKING_TOKENS");
        }

        // Auth Hygiene: set ONLY ANTHROPIC_AUTH_TOKEN and strip ANTHROPIC_API_KEY
        // so Claude Code never emits its dual-auth conflict warning or retries auth.
        if let Some((base_url, api_key)) = custom_conn {
            let base = base_url.trim();
            if !base.is_empty() {
                cmd.env("ANTHROPIC_BASE_URL", base);
            }
            let key = api_key.trim();
            if !key.is_empty() {
                cmd.env("ANTHROPIC_AUTH_TOKEN", key);
                cmd.env_remove("ANTHROPIC_API_KEY");
            }
        } else if std::env::var("ANTHROPIC_AUTH_TOKEN")
            .ok()
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
        {
            cmd.env_remove("ANTHROPIC_API_KEY");
        }

        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn persistent Claude worker: {}",
                bin_path.display()
            )
        })?;

        let pid = child.id();
        let tree_guard = ProcessTreeGuard::attach(&child);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("persistent Claude worker missing piped stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("persistent Claude worker missing piped stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("persistent Claude worker missing piped stderr"))?;

        let (tx, rx) = mpsc::channel::<Result<AcpStreamEvent, String>>();
        let (perm_tx, perm_rx) = mpsc::channel::<StdioPermissionPrompt>();
        let alive = Arc::new(AtomicBool::new(true));
        let last_activity_ms = Arc::new(AtomicU64::new(now_epoch_ms()));

        let tx_out = tx.clone();
        let alive_out = Arc::clone(&alive);
        let act_out = Arc::clone(&last_activity_ms);
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_out.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Some(perm) = parse_stdio_permission_request(trimmed) {
                            let _ = perm_tx.send(perm);
                            continue;
                        }
                        let events = parse_acp_jsonl_line(trimmed);
                        for ev in events {
                            if tx_out.send(Ok(ev)).is_err() {
                                alive_out.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx_out.send(Err(format!("stdout read error: {err}")));
                        break;
                    }
                }
            }
            alive_out.store(false, Ordering::SeqCst);
        });

        let tx_err = tx;
        let act_err = Arc::clone(&last_activity_ms);
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_err.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if !is_benign_cli_stderr(trimmed)
                            && tx_err.send(Err(trimmed.to_string())).is_err()
                        {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        // Dedicated non-blocking stdin writer thread so UI thread NEVER blocks on Windows pipe write!
        let (stdin_tx, stdin_rx) = mpsc::channel::<String>();
        let alive_in = Arc::clone(&alive);
        let mut stdin_owned = stdin;
        thread::spawn(move || {
            use std::io::Write;
            while let Ok(payload) = stdin_rx.recv() {
                if stdin_owned
                    .write_all(payload.as_bytes())
                    .and_then(|_| stdin_owned.flush())
                    .is_err()
                {
                    alive_in.store(false, Ordering::SeqCst);
                    break;
                }
            }
        });

        Ok(Self {
            child: Some(child),
            _tree_guard: tree_guard,
            stdin_tx: Some(stdin_tx),
            rx,
            perm_rx,
            alive,
            last_activity_ms,
            pid,
        })
    }

    pub fn send_user_message(&mut self, prompt: &str) -> Result<()> {
        if !self.is_alive() {
            bail!(
                "persistent Claude worker (pid {}) is no longer alive",
                self.pid
            );
        }
        let Some(stdin_tx) = self.stdin_tx.as_ref() else {
            bail!("persistent Claude worker stdin is closed");
        };
        let payload = format_stream_json_user_message(prompt);
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);
        if stdin_tx.send(payload).is_err() {
            self.alive.store(false, Ordering::SeqCst);
            bail!("failed to enqueue stream-json user message to Claude stdin");
        }
        Ok(())
    }

    /// Responds to a Claude `--permission-prompt-tool stdio` `control_request` over stdin.
    pub fn respond_permission(&mut self, request_id: &str, allow: bool) -> Result<()> {
        let Some(stdin_tx) = self.stdin_tx.as_ref() else {
            bail!("persistent Claude worker stdin is closed");
        };
        let line = format_claude_permission_response(request_id, allow);
        stdin_tx
            .send(line)
            .map_err(|_| anyhow!("failed to enqueue Claude permission control_response"))
    }

    pub fn poll_permission_requests(&mut self) -> Vec<StdioPermissionPrompt> {
        let mut out = Vec::new();
        while let Ok(p) = self.perm_rx.try_recv() {
            out.push(p);
        }
        out
    }

    pub fn poll_events(&mut self) -> Vec<Result<AcpStreamEvent, String>> {
        let mut out = Vec::new();
        for _ in 0..64 {
            match self.rx.try_recv() {
                Ok(item) => out.push(item),
                Err(_) => break,
            }
        }
        if self.alive.load(Ordering::SeqCst) {
            if let Some(child) = self.child.as_mut() {
                if let Ok(Some(_)) = child.try_wait() {
                    self.alive.store(false, Ordering::SeqCst);
                }
            }
        }
        coalesce_stream_events(out)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn idle_ms(&self) -> u64 {
        now_epoch_ms().saturating_sub(self.last_activity_ms.load(Ordering::Relaxed))
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn kill(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        self.stdin_tx.take();
        let guard = self._tree_guard.take();
        if let Some(child) = self.child.take() {
            reap_child_nonblocking(child, guard);
        }
    }
}

impl Drop for PersistentClaudeWorker {
    fn drop(&mut self) {
        self.kill();
    }
}

// ============================================================================
// 2b. Persistent Antigravity (`agy`) Stream-JSON Worker
// ============================================================================

/// Formats one Antigravity (`agy --input-format stream-json`) NDJSON user message line (UTF-8, no BOM).
pub fn format_agy_stream_json_user_message(prompt: &str) -> String {
    let payload = serde_json::json!({
        "event": "user",
        "message": {
            "role": "user",
            "content": [
                {
                    "type": "text",
                    "text": prompt,
                }
            ]
        }
    });
    let mut line = payload.to_string();
    line.push('\n');
    line
}

/// Returns `true` when CLI stderr/error indicates a stale or foreign `--resume` / `--session` ID
/// that no longer exists on disk, so Nakroth can clear the ID and retry cleanly as a fresh session.
pub fn is_stale_session_error(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    (lower.contains("session") && (lower.contains("not found") || lower.contains("does not exist") || lower.contains("unknown session") || lower.contains("invalid session")))
        || (lower.contains("conversation") && (lower.contains("not found") || lower.contains("no conversation found")))
}

/// Returns `true` when a line is Rust `tracing` / `env_logger` diagnostic output from Codex CLI,
/// RMCP transport workers, or skill loaders (e.g. `2026-11-27T04:03:16.339863Z ERROR codex_core::...`).
pub fn is_codex_tracing_noise(line: &str) -> bool {
    let l = line.trim();
    if l.starts_with('{') {
        return false;
    }
    if acp_client::codex_advisory(l) {
        return true;
    }
    if l.is_empty() {
        return true;
    }
    let lower = l.to_ascii_lowercase();
    if lower.starts_with("reading additional input from stdin")
        || lower.starts_with("reading prompt from stdin")
        || lower.starts_with("openai codex v")
        || lower.contains("codex_core::")
        || lower.contains("rmcp::transport::")
        || lower.contains("rmcp::service::")
        || lower.contains("codex_rmcp::")
        || lower.contains("codex_exec::")
        || lower.contains("codex_otel::")
        || lower.contains("codex_mcp")
        || lower.contains("failed to load skill ")
    {
        return true;
    }
    // ISO-8601 Rust tracing prefix: `2026-11-27T04:03:16.339863Z ERROR ...` / `WARN` / `INFO` / `DEBUG` / `TRACE`
    let b = l.as_bytes();
    if b.len() >= 25
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && (l.contains(" ERROR ")
            || l.contains(" WARN ")
            || l.contains(" INFO ")
            || l.contains(" DEBUG ")
            || l.contains(" TRACE "))
    {
        return true;
    }
    false
}

/// Returns `true` when a CLI stderr line is benign diagnostic noise rather than a real error.
pub fn is_benign_cli_stderr(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() {
        return true;
    }
    if is_codex_tracing_noise(l) {
        return true;
    }
    let lower = l.to_ascii_lowercase();
    lower.starts_with("warning:")
        || lower.starts_with("[claude-code:")
        || lower.starts_with("debugger attached")
        || lower.starts_with("waiting for the debugger")
        || lower.starts_with("reading prompt from piped stdin")
        || lower.starts_with("still starting after")
        || lower.starts_with("fetching available models")
        || lower.contains("experimentalwarning:")
        || lower.contains("deprecationwarning:")
        || lower.contains("punycode")
        || lower.starts_with("logs: ")
}

/// Returns `true` if an Antigravity model ID already encodes a reasoning-effort tier suffix
/// (e.g. `gemini-4-neon-low`, `claude-opus-5-5-high`) so passing `--effort` would conflict.
pub fn agy_model_has_effort_tier(model: &str) -> bool {
    let m = model.trim().to_ascii_lowercase();
    m.ends_with("-low")
        || m.ends_with("-medium")
        || m.ends_with("-high")
        || m.ends_with("-xhigh")
        || m.ends_with("-max")
        || m.ends_with("-minimal")
        || m.ends_with("-none")
}

/// Checks if `~/.omp/plugins/node_modules` contains any broken Windows junction or non-npm plugin
/// directory missing `package.json`, which causes Bun in `omp` to crash with `EUNKNOWN (-4094)`.
pub fn has_broken_omp_plugin_dir() -> bool {
    let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
    else {
        return false;
    };
    let nm = home.join(".omp").join("plugins").join("node_modules");
    let Ok(entries) = std::fs::read_dir(&nm) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        if name_s.starts_with('.') || name_s.starts_with('@') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() && !path.join("package.json").is_file() {
            return true;
        }
    }
    false
}

/// Normalizes a model identifier for `agy --model`:
/// - Strips Claude/magpie prefixes like `agy-cli/` and suffixes like `[1m]`
/// - Leaves native `agy models` IDs (e.g. `gemini-4-neon-low`, `gemini-3.8-flash-low`) untouched.
pub fn normalize_agy_model_id(raw: &str, effort: &str) -> Option<String> {
    let mut m = raw.trim().to_string();
    if m.is_empty() || m.eq_ignore_ascii_case("default") || m.starts_with("Default") {
        return None;
    }
    if let Some(stripped) = m.strip_prefix("agy-cli/") {
        m = stripped.to_string();
    }
    if let Some(idx) = m.find('[') {
        m.truncate(idx);
    }
    if let Some(idx) = m.find(" (") {
        m.truncate(idx);
    }
    m = m.trim().to_string();
    if m.is_empty() {
        return None;
    }
    let already_has_tier = agy_model_has_effort_tier(&m) || m.starts_with("gemini-pro-orchestrator");
    if !already_has_tier {
        let eff = effort.trim().to_ascii_lowercase();
        let tier = match eff.as_str() {
            "low" | "medium" | "high" | "xhigh" => eff.as_str(),
            _ => "low",
        };
        m = format!("{m}-{tier}");
    }
    Some(m)
}

/// Formats one Antigravity ACP JSON-RPC 2.0 `session/prompt` request line.
pub fn format_agy_acp_prompt_request(rpc_id: u64, session_id: &str, prompt: &str) -> String {
    let mut s = serde_json::json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "method": "session/prompt",
        "params": {
            "sessionId": session_id,
            "prompt": [
                {
                    "type": "text",
                    "text": prompt,
                }
            ]
        }
    })
    .to_string();
    s.push('\n');
    s
}

/// Formats one Antigravity ACP JSON-RPC 2.0 `session/cancel` notification line.
pub fn format_agy_acp_cancel_notification(session_id: &str) -> String {
    let mut s = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session/cancel",
        "params": {
            "sessionId": session_id,
        }
    })
    .to_string();
    s.push('\n');
    s
}

/// Formats one Antigravity ACP JSON-RPC 2.0 `session/set_model` request line.
pub fn format_agy_acp_set_model_request(rpc_id: u64, session_id: &str, model_id: &str) -> String {
    let mut s = serde_json::json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "method": "session/set_model",
        "params": {
            "sessionId": session_id,
            "modelId": model_id,
        }
    })
    .to_string();
    s.push('\n');
    s
}

/// Formats one Antigravity ACP JSON-RPC 2.0 `session/set_mode` request line.
pub fn format_agy_acp_set_mode_request(rpc_id: u64, session_id: &str, mode_id: &str) -> String {
    let mut s = serde_json::json!({
        "jsonrpc": "2.0",
        "id": rpc_id,
        "method": "session/set_mode",
        "params": {
            "sessionId": session_id,
            "modeId": mode_id,
        }
    })
    .to_string();
    s.push('\n');
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgyTransportMode {
    AcpJsonRpc,
    StreamJsonFallback,
}

/// Long-lived Antigravity (`agy`) CLI worker modeled directly on Kybern (`antigravity/acp.rs`).
/// Primary transport: persistent `agy acp --stdio` JSON-RPC 2.0 (~3s warm boot, live `session/set_model`,
/// graceful `session/cancel`, real `agent_thought_chunk` streaming, zero `--effort` conflicts).
/// Automatic fallback: `--print= --input-format stream-json --output-format stream-json` for legacy `agy`.
/// Loads enabled workspace `.mcp.json` stdio MCP server entries formatted for ACP `session/new`.
fn load_workspace_acp_mcp_servers(cwd: &str) -> Vec<serde_json::Value> {
    let broker = agent_skills::mcp::McpClientBroker::load_workspace_mcp_json(Path::new(cwd));
    broker
        .servers
        .into_iter()
        .filter(|s| s.enabled && !s.command.trim().is_empty())
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "command": s.command,
                "args": s.args,
                "env": []
            })
        })
        .collect()
}

pub struct PersistentAgyWorker {
    child: Option<Child>,
    _tree_guard: Option<ProcessTreeGuard>,
    stdin: Option<Arc<Mutex<ChildStdin>>>,
    rx: mpsc::Receiver<Result<AcpStreamEvent, String>>,
    perm_rx: mpsc::Receiver<StdioPermissionPrompt>,
    alive: Arc<AtomicBool>,
    last_activity_ms: Arc<AtomicU64>,
    transport: AgyTransportMode,
    session_id: Arc<Mutex<Option<String>>>,
    next_rpc_id: AtomicU64,
    pid: u32,
}

impl PersistentAgyWorker {
    pub fn spawn(
        bin_path: &Path,
        cwd: &str,
        model: Option<&str>,
        perm_mode: &str,
        resume_sid: Option<&str>,
        effort: &str,
    ) -> Result<Self> {
        // Primary Kybern-grade fast path: persistent `agy acp --stdio` JSON-RPC 2.0
        if let Ok(worker) = Self::spawn_acp(bin_path, cwd, model, perm_mode, resume_sid, effort) {
            return Ok(worker);
        }
        // Seamless fallback for older `agy` binaries lacking `acp` subcommand
        Self::spawn_stream_json(bin_path, cwd, model, perm_mode, resume_sid, effort)
    }

    fn spawn_acp(
        bin_path: &Path,
        cwd: &str,
        model: Option<&str>,
        perm_mode: &str,
        resume_sid: Option<&str>,
        effort: &str,
    ) -> Result<Self> {
        let mut cmd = build_cli_command(bin_path);
        cmd.args(["acp", "--stdio"]);

        let perm_trimmed = perm_mode.trim();
        let auto_approve = matches!(perm_trimmed, "autopilot" | "bypassPermissions" | "auto");
        if matches!(perm_trimmed, "autopilot" | "bypassPermissions") {
            cmd.arg("--dangerously-skip-permissions");
        }

        let cwd_resolved = if !cwd.trim().is_empty() && Path::new(cwd.trim()).is_dir() {
            cwd.trim().to_string()
        } else {
            std::env::current_dir()
                .ok()
                .and_then(|p| p.to_str().map(str::to_string))
                .unwrap_or_else(|| ".".to_string())
        };
        if Path::new(&cwd_resolved).is_dir() {
            cmd.current_dir(&cwd_resolved);
        }

        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        cmd.env_remove("NODE_OPTIONS");
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn persistent Antigravity ACP worker: {}",
                bin_path.display()
            )
        })?;

        let pid = child.id();
        let tree_guard = ProcessTreeGuard::attach(&child);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("persistent agy acp worker missing piped stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("persistent agy acp worker missing piped stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("persistent agy acp worker missing piped stderr"))?;

        let stdin_arc = Arc::new(Mutex::new(stdin));
        let (tx, rx) = mpsc::channel::<Result<AcpStreamEvent, String>>();
        let (perm_tx, perm_rx) = mpsc::channel::<StdioPermissionPrompt>();
        let alive = Arc::new(AtomicBool::new(true));
        let last_activity_ms = Arc::new(AtomicU64::new(now_epoch_ms()));
        let session_id: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<String, String>>();
        let ready_tx = Arc::new(Mutex::new(Some(ready_tx)));

        let tx_out = tx.clone();
        let alive_out = Arc::clone(&alive);
        let act_out = Arc::clone(&last_activity_ms);
        let sid_out = Arc::clone(&session_id);
        let stdin_reply = Arc::clone(&stdin_arc);
        let ready_out = Arc::clone(&ready_tx);
        let resume_sid_owned = resume_sid
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let had_resume = resume_sid_owned.is_some();
        let cwd_for_fallback = cwd_resolved.clone();
        let mcp_servers_acp = load_workspace_acp_mcp_servers(&cwd_resolved);
        let mcp_servers_fallback = mcp_servers_acp.clone();

        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut retried_load_as_new = false;
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_out.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Some(mut perm) = parse_stdio_permission_request(trimmed) {
                            if auto_approve {
                                let resp = format_acp_permission_response(&perm.request_id, true);
                                if let Ok(mut g) = stdin_reply.lock() {
                                    let _ = g.write_all(resp.as_bytes()).and_then(|_| g.flush());
                                }
                            } else {
                                perm.protocol = PermissionProtocol::AgyAcpJsonRpc;
                                let _ = perm_tx.send(perm);
                            }
                            continue;
                        }
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            let id_num = val.get("id").and_then(|v| v.as_u64());
                            if matches!(id_num, Some(2) | Some(3)) {
                                // v1.1.4: Persist live `agy` ACP `availableModels` when returned
                                let live_agy_models = acp_client::sync::parse_agy_available_models_payload(trimmed);
                                if !live_agy_models.is_empty() {
                                    acp_client::sync::save_agy_live_models_cache(&live_agy_models);
                                }
                                let resolved_sid = val
                                    .pointer("/result/sessionId")
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                                    .or_else(|| {
                                        // ACP `session/load` commonly returns `result: {}` without echoing `sessionId`
                                        if id_num == Some(2) && val.get("result").is_some() {
                                            resume_sid_owned.clone()
                                        } else {
                                            None
                                        }
                                    });
                                if let Some(sid) = resolved_sid {
                                    if let Ok(mut g) = sid_out.lock() {
                                        *g = Some(sid.clone());
                                    }
                                    if let Ok(mut rtx) = ready_out.lock() {
                                        if let Some(ch) = rtx.take() {
                                            let _ = ch.send(Ok(sid));
                                        }
                                    }
                                } else if let Some(err_msg) =
                                    val.pointer("/error/message").and_then(|v| v.as_str())
                                {
                                    if id_num == Some(2) && had_resume && !retried_load_as_new {
                                        retried_load_as_new = true;
                                        let new_req = serde_json::json!({
                                            "jsonrpc": "2.0",
                                            "id": 3,
                                            "method": "session/new",
                                            "params": {
                                                "cwd": cwd_for_fallback,
                                                "mcpServers": mcp_servers_fallback
                                            }
                                        })
                                        .to_string()
                                            + "\n";
                                        if let Ok(mut g) = stdin_reply.lock() {
                                            let _ = g
                                                .write_all(new_req.as_bytes())
                                                .and_then(|_| g.flush());
                                        }
                                        continue;
                                    }
                                    if let Ok(mut rtx) = ready_out.lock() {
                                        if let Some(ch) = rtx.take() {
                                            let _ = ch.send(Err(err_msg.to_string()));
                                        }
                                    }
                                    continue;
                                }
                            }
                        }
                        let events = parse_acp_jsonl_line(trimmed);
                        for ev in events {
                            if let AcpStreamEvent::SessionStarted { ref session_id, .. } = ev {
                                if !session_id.is_empty() {
                                    if let Ok(mut g) = sid_out.lock() {
                                        *g = Some(session_id.clone());
                                    }
                                }
                            }
                            if tx_out.send(Ok(ev)).is_err() {
                                alive_out.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx_out.send(Err(format!("agy acp stdout read error: {err}")));
                        break;
                    }
                }
            }
            alive_out.store(false, Ordering::SeqCst);
            if let Ok(mut rtx) = ready_out.lock() {
                if let Some(ch) = rtx.take() {
                    let _ = ch.send(Err("agy acp exited before handshake".to_string()));
                }
            }
        });

        let tx_err = tx;
        let act_err = Arc::clone(&last_activity_ms);
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_err.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if !is_benign_cli_stderr(trimmed)
                            && tx_err.send(Err(trimmed.to_string())).is_err()
                        {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        let init_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientCapabilities": {},
                "clientInfo": { "name": "nakroth", "version": "1.1.1" }
            }
        })
        .to_string()
            + "\n";

        let sess_req = if let Some(sid) = resume_sid.map(str::trim).filter(|s| !s.is_empty()) {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/load",
                "params": {
                    "sessionId": sid,
                    "cwd": cwd_resolved,
                    "mcpServers": mcp_servers_acp
                }
            })
            .to_string()
                + "\n"
        } else {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": {
                    "cwd": cwd_resolved,
                    "mcpServers": mcp_servers_acp
                }
            })
            .to_string()
                + "\n"
        };

        {
            let mut g = stdin_arc
                .lock()
                .map_err(|_| anyhow!("agy acp stdin mutex poisoned"))?;
            g.write_all(init_req.as_bytes())
                .and_then(|_| g.write_all(sess_req.as_bytes()))
                .and_then(|_| g.flush())
                .context("failed to write agy acp handshake")?;
        }

        let sid_res = ready_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("agy acp handshake timed out"))
            .and_then(|r| r.map_err(|e| anyhow!("agy acp handshake error: {e}")));

        let active_sid = match sid_res {
            Ok(sid) => sid,
            Err(err) => {
                drop(tree_guard);
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
        };

        let mut worker = Self {
            child: Some(child),
            _tree_guard: tree_guard,
            stdin: Some(stdin_arc),
            rx,
            perm_rx,
            alive,
            last_activity_ms,
            transport: AgyTransportMode::AcpJsonRpc,
            session_id,
            next_rpc_id: AtomicU64::new(10),
            pid,
        };

        if let Some(m) = model.and_then(|raw| normalize_agy_model_id(raw, effort)) {
            let _ = worker.set_model_live(&m, effort);
        }
        let acp_mode = match perm_trimmed {
            "plan" => Some("plan"),
            "auto" => Some("auto"),
            "accept-edits" => Some("accept-edits"),
            _ => None,
        };
        if let Some(mode_id) = acp_mode {
            let rpc_id = worker.next_rpc_id.fetch_add(1, Ordering::Relaxed);
            let line = format_agy_acp_set_mode_request(rpc_id, &active_sid, mode_id);
            let _ = worker.write_stdin_raw(&line);
        }

        Ok(worker)
    }

    fn spawn_stream_json(
        bin_path: &Path,
        cwd: &str,
        model: Option<&str>,
        perm_mode: &str,
        resume_sid: Option<&str>,
        effort: &str,
    ) -> Result<Self> {
        let mut cmd = build_cli_command(bin_path);
        cmd.args([
            "--print=",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
        ]);

        if let Some(sid) = resume_sid.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.args(["--conversation", sid]);
        }

        let resolved_model = model.and_then(|raw| normalize_agy_model_id(raw, effort));
        if let Some(ref m) = resolved_model {
            cmd.args(["--model", m]);
        }

        let eff = effort.trim().to_ascii_lowercase();
        let model_encodes_tier = resolved_model
            .as_deref()
            .map(agy_model_has_effort_tier)
            .unwrap_or(false);
        if !model_encodes_tier && matches!(eff.as_str(), "low" | "medium" | "high" | "xhigh" | "max")
        {
            cmd.args(["--effort", &eff]);
        }

        match perm_mode.trim() {
            "autopilot" | "bypassPermissions" => {
                cmd.arg("--dangerously-skip-permissions");
            }
            "plan" => {
                cmd.args(["--mode", "plan"]);
            }
            "auto" => {
                cmd.args(["--mode", "auto"]);
            }
            "accept-edits" => {
                cmd.args(["--mode", "accept-edits"]);
            }
            _ => {}
        }

        let cwd_trimmed = cwd.trim();
        if !cwd_trimmed.is_empty() && Path::new(cwd_trimmed).is_dir() {
            cmd.current_dir(cwd_trimmed);
        }

        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        cmd.env_remove("NODE_OPTIONS");

        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn persistent Antigravity (agy) worker: {}",
                bin_path.display()
            )
        })?;

        let pid = child.id();
        let tree_guard = ProcessTreeGuard::attach(&child);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("persistent agy worker missing piped stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("persistent agy worker missing piped stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("persistent agy worker missing piped stderr"))?;

        let (tx, rx) = mpsc::channel::<Result<AcpStreamEvent, String>>();
        let (_perm_tx, perm_rx) = mpsc::channel::<StdioPermissionPrompt>();
        let alive = Arc::new(AtomicBool::new(true));
        let last_activity_ms = Arc::new(AtomicU64::new(now_epoch_ms()));

        let tx_out = tx.clone();
        let alive_out = Arc::clone(&alive);
        let act_out = Arc::clone(&last_activity_ms);
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_out.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let events = parse_acp_jsonl_line(trimmed);
                        for ev in events {
                            if tx_out.send(Ok(ev)).is_err() {
                                alive_out.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                    Err(err) => {
                        let _ = tx_out.send(Err(format!("agy stdout read error: {err}")));
                        break;
                    }
                }
            }
            alive_out.store(false, Ordering::SeqCst);
        });

        let tx_err = tx;
        let act_err = Arc::clone(&last_activity_ms);
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line_res in reader.lines() {
                match line_res {
                    Ok(line) => {
                        act_err.store(now_epoch_ms(), Ordering::Relaxed);
                        let trimmed = line.trim();
                        if !is_benign_cli_stderr(trimmed)
                            && tx_err.send(Err(trimmed.to_string())).is_err()
                        {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            child: Some(child),
            _tree_guard: tree_guard,
            stdin: Some(Arc::new(Mutex::new(stdin))),
            rx,
            perm_rx,
            alive,
            last_activity_ms,
            transport: AgyTransportMode::StreamJsonFallback,
            session_id: Arc::new(Mutex::new(resume_sid.map(str::to_string))),
            next_rpc_id: AtomicU64::new(10),
            pid,
        })
    }

    fn write_stdin_raw(&mut self, payload: &str) -> Result<()> {
        let Some(stdin_arc) = self.stdin.as_ref() else {
            bail!("persistent agy worker stdin is closed");
        };
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);
        let mut guard = stdin_arc
            .lock()
            .map_err(|_| anyhow!("persistent agy stdin mutex poisoned"))?;
        if let Err(err) = guard
            .write_all(payload.as_bytes())
            .and_then(|_| guard.flush())
        {
            self.alive.store(false, Ordering::SeqCst);
            return Err(err).context("failed to write payload to agy stdin");
        }
        Ok(())
    }

    pub fn send_user_message(&mut self, prompt: &str) -> Result<()> {
        if !self.is_alive() {
            bail!(
                "persistent agy worker (pid {}) is no longer alive",
                self.pid
            );
        }
        match self.transport {
            AgyTransportMode::AcpJsonRpc => {
                let sid = self
                    .session_id
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .ok_or_else(|| anyhow!("persistent agy acp worker missing sessionId"))?;
                let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
                let payload = format_agy_acp_prompt_request(rpc_id, &sid, prompt);
                self.write_stdin_raw(&payload)
            }
            AgyTransportMode::StreamJsonFallback => {
                let payload = format_agy_stream_json_user_message(prompt);
                self.write_stdin_raw(&payload)
            }
        }
    }

    /// Live-switches model on an already-warm `agy acp` session without rebooting the process!
    pub fn set_model_live(&mut self, model: &str, effort: &str) -> bool {
        if self.transport != AgyTransportMode::AcpJsonRpc || !self.is_alive() {
            return false;
        }
        let Some(resolved) = normalize_agy_model_id(model, effort) else {
            return false;
        };
        let Some(sid) = self.session_id.lock().ok().and_then(|g| g.clone()) else {
            return false;
        };
        let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let payload = format_agy_acp_set_model_request(rpc_id, &sid, &resolved);
        self.write_stdin_raw(&payload).is_ok()
    }

    /// Gracefully cancels an in-flight turn via ACP `session/cancel` without killing the warm worker!
    pub fn abort_active_turn(&mut self) -> bool {
        if self.transport == AgyTransportMode::AcpJsonRpc && self.is_alive() {
            if let Some(sid) = self.session_id.lock().ok().and_then(|g| g.clone()) {
                let payload = format_agy_acp_cancel_notification(&sid);
                if self.write_stdin_raw(&payload).is_ok() {
                    return true;
                }
            }
        }
        self.kill();
        false
    }

    pub fn respond_permission(&mut self, request_id: &str, allow: bool) -> Result<()> {
        let line = format_acp_permission_response(request_id, allow);
        self.write_stdin_raw(&line)
    }

    pub fn poll_permission_requests(&mut self) -> Vec<StdioPermissionPrompt> {
        let mut out = Vec::new();
        while let Ok(p) = self.perm_rx.try_recv() {
            out.push(p);
        }
        out
    }

    pub fn poll_events(&mut self) -> Vec<Result<AcpStreamEvent, String>> {
        let mut out = Vec::new();
        for _ in 0..64 {
            match self.rx.try_recv() {
                Ok(item) => out.push(item),
                Err(_) => break,
            }
        }
        if self.alive.load(Ordering::SeqCst) {
            if let Some(child) = self.child.as_mut() {
                if let Ok(Some(_)) = child.try_wait() {
                    self.alive.store(false, Ordering::SeqCst);
                }
            }
        }
        coalesce_stream_events(out)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn idle_ms(&self) -> u64 {
        now_epoch_ms().saturating_sub(self.last_activity_ms.load(Ordering::Relaxed))
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn kill(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        self.stdin.take();
        let guard = self._tree_guard.take();
        if let Some(child) = self.child.take() {
            reap_child_nonblocking(child, guard);
        }
    }
}

impl Drop for PersistentAgyWorker {
    fn drop(&mut self) {
        self.kill();
    }
}

// ============================================================================
// 2c. Persistent Multi-CLI Protocol Drivers (Codex, OpenCode, OMP/Pi, Gemini, Cursor)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistentCliProtocol {
    CodexAppServer,
    OpenCodeSession,
    OmpPiRpc,
    GeminiStreamJson,
    CursorStreamJson,
}

impl PersistentCliProtocol {
    pub fn from_bin_name(bin_name: &str) -> Option<Self> {
        match bin_name.trim().to_ascii_lowercase().as_str() {
            "codex" => Some(Self::CodexAppServer),
            "opencode" => Some(Self::OpenCodeSession),
            "omp" | "pi" => Some(Self::OmpPiRpc),
            "gemini" => Some(Self::GeminiStreamJson),
            "cursor-agent" | "cursor" => Some(Self::CursorStreamJson),
            _ => None,
        }
    }

    /// Builds persistent/reusable protocol arguments for each CLI driver.
    pub fn build_turn_args(
        self,
        prompt: &str,
        model: Option<&str>,
        session_id: Option<&str>,
    ) -> Vec<String> {
        let m = sanitize_cli_model_arg(model);
        let sid = session_id.map(str::trim).filter(|s| !s.is_empty());
        let mut args = Vec::new();
        match self {
            Self::CodexAppServer => {
                args.push("exec".into());
                args.push("--json".into());
                if let Some(s) = sid {
                    args.push("resume".into());
                    args.push(s.into());
                }
                if let Some(mv) = m {
                    args.push("-m".into());
                    args.push(mv.clone());
                    if let Some(window) = acp_client::sync::codex_extended_window_for_model(&mv) {
                        args.push("-c".into());
                        args.push(format!("model_context_window={window}"));
                    }
                }
                args.push(prompt.into());
            }
            Self::OpenCodeSession => {
                args.push("run".into());
                args.push("--format".into());
                args.push("json".into());
                args.push("--thinking".into());
                if let Some(s) = sid {
                    args.push("--session".into());
                    args.push(s.into());
                }
                if let Some(mv) = m {
                    args.push("--model".into());
                    args.push(mv);
                }
                args.push(prompt.into());
            }
            Self::OmpPiRpc => {
                args.push("--mode".into());
                args.push("json".into());
                args.push("-p".into());
                if let Some(s) = sid {
                    args.push("--resume".into());
                    args.push(s.into());
                }
                if let Some(mv) = m {
                    args.push("--model".into());
                    args.push(mv);
                }
                args.push(prompt.into());
            }
            Self::GeminiStreamJson => {
                args.push("--output-format".into());
                args.push("stream-json".into());
                if let Some(s) = sid {
                    args.push("--resume".into());
                    args.push(s.into());
                }
                if let Some(mv) = m {
                    args.push("-m".into());
                    args.push(mv);
                }
                args.push("-p".into());
                args.push(prompt.into());
            }
            Self::CursorStreamJson => {
                args.push("--output-format".into());
                args.push("stream-json".into());
                if let Some(s) = sid {
                    args.push("--resume".into());
                    args.push(s.into());
                }
                if let Some(mv) = m {
                    args.push("--model".into());
                    args.push(mv);
                }
                args.push("-p".into());
                args.push(prompt.into());
            }
        }
        args
    }
}

#[derive(Default)]
pub struct CliTurn {
    stop: Option<(String, u64)>,
    has_output: bool,
    saw_error: bool,
}

fn fatal_config_line(line: &str) -> bool {
    let line = line.trim().to_ascii_lowercase();
    line.starts_with("error loading config") || line.starts_with("error: invalid transport")
        || line.starts_with("error: failed to load config") || line == "invalid transport"
}

impl CliTurn {
    fn output_finished(&self) -> bool {
        self.stop.is_some()
    }

    // One-shot CLIs may emit a final JSON frame before stderr and the process exit arrive.
    pub fn should_forward(&mut self, event: &AcpStreamEvent) -> bool {
        match event {
            AcpStreamEvent::ActivityStateChanged(acp_client::AgentActivityState::Celebrating) => return false,
            AcpStreamEvent::TurnCompleted { stop_reason, total_duration_ms } => {
                if self.stop.is_none() || acp_client::turn_stop_failed(stop_reason) {
                    self.stop = Some((stop_reason.clone(), *total_duration_ms));
                }
                return false;
            }
            AcpStreamEvent::Error { .. } => self.saw_error = true,
            AcpStreamEvent::MessageDelta { text_delta, .. } => self.has_output |= !text_delta.trim().is_empty(),
            AcpStreamEvent::ToolCallStarted { .. } => self.has_output = true,
            _ => {}
        }
        true
    }

    pub fn finish(self, exit: i32, stderr: &str) -> (Option<String>, AcpStreamEvent) {
        let empty = self.stop.is_none() && !self.has_output;
        let (mut reason, total_duration_ms) = self.stop.unwrap_or_else(|| ("end_turn".into(), 0));
        let failed_stop = acp_client::turn_stop_failed(&reason);
        let detail = if !stderr.trim().is_empty()
            && (exit != 0 || failed_stop || !self.has_output || stderr.lines().any(fatal_config_line))
        {
            Some(stderr.trim().to_string())
        } else if !self.saw_error && !failed_stop && exit != 0 {
            Some(format!("Agent process exited with code {exit}"))
        } else if empty && !self.saw_error {
            Some("Agent exited without a response".into())
        } else {
            None
        };
        if !failed_stop && (exit != 0 || self.saw_error || detail.is_some()) {
            reason = "error".into();
        }
        (detail, AcpStreamEvent::TurnCompleted { stop_reason: reason, total_duration_ms })
    }
}

/// Long-lived stdio driver for Codex / OpenCode / OMP-Pi / Gemini / Cursor with session reuse
/// and ACP JSON-RPC permission response capability.
/// - `OmpPiRpc`: keeps ONE persistent `omp --mode rpc` / `pi --mode rpc` process alive across turns.
/// - `OpenCodeSession`: keeps ONE persistent `opencode acp` JSON-RPC 2.0 server alive across turns
///   (0ms follow-up boot, 99%+ prompt cache reuse, live `session/set_config_option` model switching),
///   with automatic fallback to `opencode run --format json` if `opencode acp` is unavailable.
pub struct PersistentProtocolWorker {
    pub protocol: PersistentCliProtocol,
    bin_path: PathBuf,
    cwd: String,
    model: Option<String>,
    effort: Option<String>,
    autopilot: bool,
    disabled_mcp_servers: Vec<String>,
    connection_env: Option<(String, String)>,
    pub session_id: Option<String>,
    child: Option<Child>,
    _tree_guard: Option<ProcessTreeGuard>,
    stdin: Option<Arc<Mutex<ChildStdin>>>,
    rx: mpsc::Receiver<Result<AcpStreamEvent, String>>,
    tx: mpsc::Sender<Result<AcpStreamEvent, String>>,
    perm_rx: mpsc::Receiver<StdioPermissionPrompt>,
    perm_tx: mpsc::Sender<StdioPermissionPrompt>,
    alive: Arc<AtomicBool>,
    omp_ready: Arc<(Mutex<bool>, Condvar)>,
    omp_turn_active: Arc<AtomicBool>,
    acp_mode: bool,
    acp_failed_fallback: bool,
    acp_session_id: Arc<Mutex<Option<String>>>,
    next_rpc_id: AtomicU64,
    last_activity_ms: Arc<AtomicU64>,
    stale_session_hit: Arc<AtomicBool>,
    sqlite_locked_hit: Arc<AtomicBool>,
    sqlite_retry_at: Option<std::time::Instant>,
    exec_exit_tx: Option<mpsc::Sender<i32>>,
    exec_exited_at: Option<std::time::Instant>,
    output_finished: Arc<AtomicBool>,
    last_prompt: String,
    retried_stale_session: bool,
    sqlite_retry_count: u8,
    pid: u32,
}

impl PersistentProtocolWorker {
    pub fn new(
        protocol: PersistentCliProtocol,
        bin_path: PathBuf,
        cwd: String,
        model: Option<String>,
        session_id: Option<String>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (perm_tx, perm_rx) = mpsc::channel();
        Self {
            protocol,
            bin_path,
            cwd,
            model,
            effort: None,
            autopilot: true,
            disabled_mcp_servers: Vec::new(),
            connection_env: None,
            session_id,
            child: None,
            _tree_guard: None,
            stdin: None,
            rx,
            tx,
            perm_rx,
            perm_tx,
            alive: Arc::new(AtomicBool::new(false)),
            omp_ready: Arc::new((Mutex::new(false), Condvar::new())),
            omp_turn_active: Arc::new(AtomicBool::new(false)),
            acp_mode: false,
            acp_failed_fallback: false,
            acp_session_id: Arc::new(Mutex::new(None)),
            next_rpc_id: AtomicU64::new(10),
            last_activity_ms: Arc::new(now_epoch_ms().into()),
            stale_session_hit: Arc::new(AtomicBool::new(false)),
            sqlite_locked_hit: Arc::new(AtomicBool::new(false)),
            sqlite_retry_at: None,
            exec_exit_tx: None,
            exec_exited_at: None,
            output_finished: Default::default(),
            last_prompt: String::new(),
            retried_stale_session: false,
            sqlite_retry_count: 0,
            pid: 0,
        }
    }

    pub fn with_options(mut self, effort: Option<String>, autopilot: bool) -> Self {
        self.update_options(effort, autopilot);
        self
    }

    pub fn update_options(&mut self, effort: Option<String>, autopilot: bool) {
        self.effort = effort
            .map(|e| e.trim().to_ascii_lowercase())
            .filter(|e| !e.is_empty() && e != "default");
        self.autopilot = autopilot;
    }

    pub fn with_disabled_mcp_servers(mut self, disabled: Vec<String>) -> Self {
        self.disabled_mcp_servers = disabled;
        self
    }

    pub fn set_disabled_mcp_servers(&mut self, disabled: Vec<String>) {
        self.disabled_mcp_servers = disabled;
    }

    pub fn with_connection_env(mut self, conn_env: Option<(String, String)>) -> Self {
        self.connection_env = conn_env;
        self
    }

    /// Formats a Kybern/Pi `--mode rpc` NDJSON prompt command.
    pub fn format_omp_rpc_prompt(prompt: &str) -> String {
        let mut s = serde_json::json!({
            "type": "prompt",
            "message": prompt,
        })
        .to_string();
        s.push('\n');
        s
    }

    /// Formats a live `omp --mode rpc` model-switch command (`set_model`) without rebooting.
    /// Strips optional `:low`/`:high`/`:max` effort suffixes so OMP's `modelId` lookup always matches.
    pub fn format_omp_rpc_set_model(model: &str) -> Option<String> {
        let clean = sanitize_cli_model_arg(Some(model))?;
        let strip_effort = |s: &str| -> String {
            if let Some((base, suffix)) = s.rsplit_once(':') {
                if matches!(
                    suffix.to_ascii_lowercase().as_str(),
                    "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "auto"
                ) {
                    return base.to_string();
                }
            }
            s.to_string()
        };
        let payload = if let Some((prov, mid)) = clean.split_once('/') {
            serde_json::json!({
                "type": "set_model",
                "provider": prov,
                "modelId": strip_effort(mid),
            })
        } else {
            serde_json::json!({
                "type": "set_model",
                "modelId": strip_effort(&clean),
            })
        };
        let mut s = payload.to_string();
        s.push('\n');
        Some(s)
    }

    /// Formats a live `omp --mode rpc` thinking-level switch command (`set_thinking_level`).
    pub fn format_omp_rpc_set_thinking_level(effort: &str) -> Option<String> {
        let eff = effort.trim().to_ascii_lowercase();
        if !matches!(
            eff.as_str(),
            "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "auto"
        ) {
            return None;
        }
        let mut s = serde_json::json!({
            "type": "set_thinking_level",
            "level": eff,
        })
        .to_string();
        s.push('\n');
        Some(s)
    }

    /// Formats an ACP JSON-RPC 2.0 `session/set_config_option` request (used by `opencode acp`
    /// for zero-reboot live model switching).
    pub fn format_acp_set_config_option(
        rpc_id: u64,
        session_id: &str,
        config_id: &str,
        value: &str,
    ) -> String {
        let mut s = serde_json::json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "method": "session/set_config_option",
            "params": {
                "sessionId": session_id,
                "configId": config_id,
                "value": value,
            }
        })
        .to_string();
        s.push('\n');
        s
    }

    /// Live-switches model on an already-warm `omp`/`pi --mode rpc` OR `opencode acp` process (0ms latency).
    /// Returns `false` if the worker is not warm/ready yet so the caller safely spawns cleanly.
    pub fn set_model_live(&mut self, model: &str) -> bool {
        if !self.alive.load(Ordering::SeqCst) {
            return false;
        }
        if self.protocol == PersistentCliProtocol::OpenCodeSession && self.acp_mode {
            let Some(clean) = sanitize_cli_model_arg(Some(model)) else {
                return false;
            };
            let Some(sid) = self.acp_session_id.lock().ok().and_then(|g| g.clone()) else {
                return false;
            };
            let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
            let line = Self::format_acp_set_config_option(rpc_id, &sid, "model", &clean);
            if self.write_stdin_line(&line).is_ok() {
                self.model = Some(clean);
                return true;
            }
            return false;
        }
        if self.protocol != PersistentCliProtocol::OmpPiRpc {
            return false;
        }
        let is_ready = self.omp_ready.0.lock().map(|g| *g).unwrap_or(false);
        if !is_ready {
            return false;
        }
        let Some(line) = Self::format_omp_rpc_set_model(model) else {
            return false;
        };
        if self.write_stdin_line(&line).is_ok() {
            self.model = Some(model.to_string());
            true
        } else {
            false
        }
    }

    /// Live-switches reasoning effort on an already-warm `omp --mode rpc` process.
    pub fn set_thinking_level_live(&mut self, effort: &str) -> bool {
        if self.protocol != PersistentCliProtocol::OmpPiRpc || !self.alive.load(Ordering::SeqCst) {
            return false;
        }
        let is_ready = self.omp_ready.0.lock().map(|g| *g).unwrap_or(false);
        if !is_ready {
            return false;
        }
        let Some(line) = Self::format_omp_rpc_set_thinking_level(effort) else {
            return false;
        };
        if self.write_stdin_line(&line).is_ok() {
            self.effort = Some(effort.trim().to_ascii_lowercase());
            true
        } else {
            false
        }
    }

    fn write_stdin_line(&mut self, line: &str) -> Result<()> {
        let Some(stdin_arc) = self.stdin.as_ref() else {
            bail!("protocol worker stdin is closed");
        };
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);
        let mut guard = stdin_arc
            .lock()
            .map_err(|_| anyhow!("protocol worker stdin mutex poisoned"))?;
        guard
            .write_all(line.as_bytes())
            .and_then(|_| guard.flush())
            .context("failed to write JSONL command to protocol worker stdin")
    }

    /// Silently pre-warms a persistent worker (`omp --mode rpc`, `pi --mode rpc`, or `opencode acp`)
    /// in the background (zero prompt, zero tokens, zero CMD popup) so the user's very first message
    /// executes with 0ms boot!
    pub fn warm_up_persistent(&mut self) -> Result<()> {
        match self.protocol {
            PersistentCliProtocol::OmpPiRpc => {
                if self.alive.load(Ordering::SeqCst) && self.stdin.is_some() {
                    return Ok(());
                }
                self.spawn_omp_rpc_process()
            }
            PersistentCliProtocol::OpenCodeSession => {
                if self.acp_failed_fallback {
                    return Ok(());
                }
                if self.alive.load(Ordering::SeqCst) && self.stdin.is_some() && self.acp_mode {
                    return Ok(());
                }
                self.spawn_opencode_acp_process()
            }
            _ => Ok(()),
        }
    }

    pub fn warm_up_omp_rpc(&mut self) -> Result<()> {
        self.warm_up_persistent()
    }

    /// Resolves `opencode.cmd` npm wrapper directly to `opencode.exe` when present on Windows
    /// so we avoid an extra `cmd.exe` shim process and get clean direct stdio pipes.
    fn resolve_direct_opencode_exe(bin_path: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            let ext = bin_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "cmd" || ext == "bat" {
                if let Ok(contents) = std::fs::read_to_string(bin_path) {
                    for line in contents.lines() {
                        let t = line.trim();
                        if let Some(start) = t.find('"') {
                            if let Some(end_rel) = t[start + 1..].find('"') {
                                let candidate = &t[start + 1..start + 1 + end_rel];
                                if candidate.to_ascii_lowercase().ends_with("opencode.exe") {
                                    let pb = PathBuf::from(candidate);
                                    if pb.is_file() {
                                        return pb;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        bin_path.to_path_buf()
    }

    /// Spawns ONE persistent `opencode acp` JSON-RPC 2.0 server process and completes
    /// `initialize` + `session/load` (or `session/new`). Keeps prompt cache & MCP/plugins warm
    /// across turns (drops Turn 2+ latency from ~11s cold boot down to ~2s warm!).
    fn spawn_opencode_acp_process(&mut self) -> Result<()> {
        let exe_path = Self::resolve_direct_opencode_exe(&self.bin_path);
        let mut cmd = build_cli_command(&exe_path);
        cmd.arg("acp");

        let cwd_resolved = if !self.cwd.trim().is_empty() && Path::new(self.cwd.trim()).is_dir() {
            self.cwd.trim().to_string()
        } else {
            std::env::current_dir()
                .ok()
                .and_then(|p| p.to_str().map(str::to_string))
                .unwrap_or_else(|| ".".to_string())
        };
        if Path::new(&cwd_resolved).is_dir() {
            cmd.current_dir(&cwd_resolved);
        }

        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        if !self.disabled_mcp_servers.is_empty() {
            cmd.env("NAKROTH_DISABLED_MCP_SERVERS", self.disabled_mcp_servers.join(","));
        }
        cmd.env_remove("NODE_OPTIONS");
        if let Some((ref base_url, ref api_key)) = self.connection_env {
            if !base_url.trim().is_empty() {
                cmd.env("OPENAI_BASE_URL", base_url);
                cmd.env("ANTHROPIC_BASE_URL", base_url);
                cmd.env("OPENCODE_BASE_URL", base_url);
            }
            if !api_key.trim().is_empty() {
                cmd.env("OPENAI_API_KEY", api_key);
                cmd.env("ANTHROPIC_AUTH_TOKEN", api_key);
                cmd.env("OPENCODE_API_KEY", api_key);
            }
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                self.acp_failed_fallback = true;
                return Err(err).with_context(|| {
                    format!(
                        "failed to spawn persistent opencode acp worker: {}",
                        exe_path.display()
                    )
                });
            }
        };

        let pid = child.id();
        let tree_guard = ProcessTreeGuard::attach(&child);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("persistent opencode acp worker missing piped stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("persistent opencode acp worker missing piped stdout"))?;
        let stderr = child.stderr.take();

        let stdin_arc = Arc::new(Mutex::new(stdin));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<String, String>>();
        let ready_tx = Arc::new(Mutex::new(Some(ready_tx)));
        if let Ok(mut g) = self.acp_session_id.lock() {
            *g = None;
        }
        self.alive.store(true, Ordering::SeqCst);
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);

        let tx_out = self.tx.clone();
        let perm_tx = self.perm_tx.clone();
        let alive_out = Arc::clone(&self.alive);
        let act_out = Arc::clone(&self.last_activity_ms);
        let sid_out = Arc::clone(&self.acp_session_id);
        let stdin_reply = Arc::clone(&stdin_arc);
        let ready_out = Arc::clone(&ready_tx);
        let auto_approve = self.autopilot;
        let resume_sid = self
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let resume_sid_for_load = resume_sid.clone();
        let had_resume = resume_sid.is_some();
        let cwd_for_fallback = cwd_resolved.clone();
        let mcp_servers_oc = load_workspace_acp_mcp_servers(&cwd_resolved);
        let mcp_servers_oc_fallback = mcp_servers_oc.clone();

        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut retried_load_as_new = false;
            for line in reader.lines().map_while(Result::ok) {
                act_out.store(now_epoch_ms(), Ordering::Relaxed);
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(perm) = parse_stdio_permission_request(trimmed) {
                    if auto_approve {
                        let resp = format_acp_permission_response(&perm.request_id, true);
                        if let Ok(mut g) = stdin_reply.lock() {
                            let _ = g.write_all(resp.as_bytes()).and_then(|_| g.flush());
                        }
                    } else {
                        let _ = perm_tx.send(perm);
                    }
                    continue;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    let id_num = val.get("id").and_then(|v| v.as_u64());
                    if matches!(id_num, Some(2) | Some(3)) {
                        let resolved_sid = val
                            .pointer("/result/sessionId")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .or_else(|| {
                                if id_num == Some(2) && val.get("result").is_some() {
                                    resume_sid_for_load.clone()
                                } else {
                                    None
                                }
                            });
                        if let Some(sid) = resolved_sid {
                            if let Ok(mut g) = sid_out.lock() {
                                *g = Some(sid.clone());
                            }
                            if let Ok(mut rtx) = ready_out.lock() {
                                if let Some(ch) = rtx.take() {
                                    let _ = ch.send(Ok(sid));
                                }
                            }
                        } else if let Some(err_msg) =
                            val.pointer("/error/message").and_then(|v| v.as_str())
                        {
                            if id_num == Some(2) && had_resume && !retried_load_as_new {
                                retried_load_as_new = true;
                                let new_req = serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": 3,
                                    "method": "session/new",
                                    "params": {
                                        "cwd": cwd_for_fallback,
                                        "mcpServers": mcp_servers_oc_fallback
                                    }
                                })
                                .to_string()
                                    + "\n";
                                if let Ok(mut g) = stdin_reply.lock() {
                                    let _ = g.write_all(new_req.as_bytes()).and_then(|_| g.flush());
                                }
                                continue;
                            }
                            if let Ok(mut rtx) = ready_out.lock() {
                                if let Some(ch) = rtx.take() {
                                    let _ = ch.send(Err(err_msg.to_string()));
                                }
                            }
                            continue;
                        }
                    }
                }
                let events = parse_acp_jsonl_line(trimmed);
                for ev in events {
                    if let AcpStreamEvent::SessionStarted { ref session_id, .. } = ev {
                        if !session_id.is_empty() {
                            if let Ok(mut g) = sid_out.lock() {
                                *g = Some(session_id.clone());
                            }
                        }
                    }
                    if tx_out.send(Ok(ev)).is_err() {
                        alive_out.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            }
            alive_out.store(false, Ordering::SeqCst);
            if let Ok(mut rtx) = ready_out.lock() {
                if let Some(ch) = rtx.take() {
                    let _ = ch.send(Err("opencode acp exited before handshake".to_string()));
                }
            }
        });

        if let Some(err) = stderr {
            let act_err = Arc::clone(&self.last_activity_ms);
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for _line in reader.lines().map_while(Result::ok) {
                    act_err.store(now_epoch_ms(), Ordering::Relaxed);
                }
            });
        }

        let init_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": 1,
                "clientCapabilities": {},
                "clientInfo": { "name": "nakroth", "version": "1.1.4" }
            }
        })
        .to_string()
            + "\n";

        let sess_req = if let Some(ref sid) = resume_sid {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/load",
                "params": {
                    "sessionId": sid,
                    "cwd": cwd_resolved,
                    "mcpServers": mcp_servers_oc
                }
            })
            .to_string()
                + "\n"
        } else {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": {
                    "cwd": cwd_resolved,
                    "mcpServers": mcp_servers_oc
                }
            })
            .to_string()
                + "\n"
        };

        if let Ok(mut g) = stdin_arc.lock() {
            if let Err(err) = g
                .write_all(init_req.as_bytes())
                .and_then(|_| g.write_all(sess_req.as_bytes()))
                .and_then(|_| g.flush())
            {
                self.alive.store(false, Ordering::SeqCst);
                drop(tree_guard);
                let _ = child.kill();
                let _ = child.wait();
                self.acp_failed_fallback = true;
                return Err(err).context("failed to write opencode acp handshake");
            }
        }

        let sid_res = ready_rx
            .recv_timeout(Duration::from_secs(15))
            .map_err(|_| anyhow!("opencode acp handshake timed out"))
            .and_then(|r| r.map_err(|e| anyhow!("opencode acp handshake error: {e}")));

        let active_sid = match sid_res {
            Ok(sid) => sid,
            Err(err) => {
                self.alive.store(false, Ordering::SeqCst);
                drop(tree_guard);
                let _ = child.kill();
                let _ = child.wait();
                self.acp_failed_fallback = true;
                return Err(err);
            }
        };

        self.pid = pid;
        self._tree_guard = tree_guard;
        self.stdin = Some(stdin_arc);
        self.child = Some(child);
        self.acp_mode = true;
        self.session_id = Some(active_sid.clone());

        if let Some(mv) = sanitize_cli_model_arg(self.model.as_deref()) {
            let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
            let line = Self::format_acp_set_config_option(rpc_id, &active_sid, "model", &mv);
            let _ = self.write_stdin_line(&line);
        }

        Ok(())
    }

    fn send_opencode_acp_turn(&mut self, prompt: &str) -> Result<()> {
        self.last_prompt = prompt.to_string();
        self.stale_session_hit.store(false, Ordering::SeqCst);
        self.sqlite_locked_hit.store(false, Ordering::SeqCst);

        if !self.alive.load(Ordering::SeqCst) || self.stdin.is_none() || !self.acp_mode {
            self.spawn_opencode_acp_process()?;
        }

        let sid = self
            .acp_session_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .or_else(|| self.session_id.clone())
            .ok_or_else(|| anyhow!("persistent opencode acp worker missing sessionId"))?;
        let rpc_id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let payload = format_agy_acp_prompt_request(rpc_id, &sid, prompt);
        if self.write_stdin_line(&payload).is_ok() {
            return Ok(());
        }
        // Broken pipe: respawn once cleanly and retry
        self.kill_active_turn();
        self.spawn_opencode_acp_process()?;
        let sid2 = self
            .acp_session_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| anyhow!("persistent opencode acp worker missing sessionId after respawn"))?;
        let rpc_id2 = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let payload2 = format_agy_acp_prompt_request(rpc_id2, &sid2, prompt);
        self.write_stdin_line(&payload2)
    }

    /// Spawns or reuses a persistent `omp --mode rpc` / `pi --mode rpc` worker (Kybern `pi.rs` model).
    fn send_omp_rpc_turn(&mut self, prompt: &str) -> Result<()> {
        self.last_prompt = prompt.to_string();
        self.stale_session_hit.store(false, Ordering::SeqCst);
        self.sqlite_locked_hit.store(false, Ordering::SeqCst);
        self.omp_turn_active.store(true, Ordering::SeqCst);

        if !self.alive.load(Ordering::SeqCst) || self.stdin.is_none() {
            self.spawn_omp_rpc_process()?;
        }

        let prompt_line = Self::format_omp_rpc_prompt(prompt);
        let already_ready = self.omp_ready.0.lock().map(|g| *g).unwrap_or(false);
        if already_ready {
            if self.write_stdin_line(&prompt_line).is_ok() {
                return Ok(());
            }
            // Broken pipe: respawn cleanly and queue behind ready handshake.
            self.kill_active_turn();
            self.spawn_omp_rpc_process()?;
        }

        let Some(stdin_init) = self.stdin.as_ref().map(Arc::clone) else {
            bail!("OMP RPC stdin unavailable after spawn");
        };
        let ready_wait = Arc::clone(&self.omp_ready);
        let alive_wait = Arc::clone(&self.alive);
        let act_init = Arc::clone(&self.last_activity_ms);
        thread::spawn(move || {
            let (lock, cvar) = &*ready_wait;
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            if let Ok(mut guard) = lock.lock() {
                while !*guard && alive_wait.load(Ordering::SeqCst) {
                    let now = std::time::Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let slice = (deadline - now).min(Duration::from_millis(250));
                    let (g, _) = match cvar.wait_timeout(guard, slice) {
                        Ok(pair) => pair,
                        Err(_) => return,
                    };
                    guard = g;
                }
            }
            if !alive_wait.load(Ordering::SeqCst) {
                return;
            }
            act_init.store(now_epoch_ms(), Ordering::Relaxed);
            if let Ok(mut g) = stdin_init.lock() {
                let _ = g.write_all(prompt_line.as_bytes());
                let _ = g.flush();
            }
        });
        Ok(())
    }

    fn spawn_omp_rpc_process(&mut self) -> Result<()> {
        self.omp_ready = Arc::new((Mutex::new(false), Condvar::new()));

        let is_pi_bin = self
            .bin_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("pi"))
            .unwrap_or(false);

        let mut cmd = build_cli_command(&self.bin_path);
        cmd.args(["--mode", "rpc"]);
        if !is_pi_bin {
            if !self.cwd.trim().is_empty() && Path::new(&self.cwd).is_dir() {
                cmd.args(["--cwd", self.cwd.trim()]);
            }
            cmd.args([
                "--approval-mode",
                if self.autopilot { "yolo" } else { "always-ask" },
            ]);
            // Avoid background title-generator colliding with providers that cap maxInFlightRequests=1
            cmd.arg("--no-title");
            // Headless RPC mode: skip interactive TUI extensions by default so OMP boots in ~1.3s
            // instead of stalling 20s+ in `loadExtensions` / TUI hooks. Set NAKROTH_OMP_EXTENSIONS=1 to opt in.
            let allow_ext = std::env::var("NAKROTH_OMP_EXTENSIONS")
                .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
                .unwrap_or(false);
            if !allow_ext {
                cmd.arg("--no-extensions");
            }
            if let Ok(raw_prof) = std::env::var("OMP_PROFILE") {
                if let Some(clean_prof) = normalize_omp_profile(Some(&raw_prof)) {
                    cmd.env("OMP_PROFILE", clean_prof);
                } else {
                    cmd.env_remove("OMP_PROFILE");
                }
            }
        }

        let had_resume_sid = self
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
        if let Some(sid) = self.session_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if is_pi_bin {
                cmd.args(["--session", sid]);
            } else {
                cmd.args(["--resume", sid]);
            }
        }
        if let Some(mv) = sanitize_cli_model_arg(self.model.as_deref()) {
            if is_pi_bin {
                // Pi CLI supports `--provider <name> --model <id>` so model IDs containing `/`
                // (e.g. `magpie/codex/gpt-6.2-sol`) resolve unambiguously!
                if let Some((prov, mid)) = mv.split_once('/') {
                    if !prov.is_empty() && !mid.is_empty() {
                        cmd.args(["--provider", prov, "--model", mid]);
                    } else {
                        cmd.args(["--model", &mv]);
                    }
                } else {
                    cmd.args(["--model", &mv]);
                }
            } else {
                cmd.args(["--model", &mv]);
            }
        }
        if let Some(ref eff) = self.effort {
            let valid_thinking = if is_pi_bin {
                matches!(
                    eff.as_str(),
                    "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                )
            } else {
                matches!(
                    eff.as_str(),
                    "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "auto"
                )
            };
            if valid_thinking {
                cmd.args(["--thinking", eff]);
            }
        }
        if !self.cwd.trim().is_empty() && Path::new(&self.cwd).is_dir() {
            cmd.current_dir(&self.cwd);
        }
        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        if !self.disabled_mcp_servers.is_empty() {
            cmd.env("NAKROTH_DISABLED_MCP_SERVERS", self.disabled_mcp_servers.join(","));
        }
        cmd.env_remove("NODE_OPTIONS");
        if let Some((ref base_url, ref api_key)) = self.connection_env {
            if !base_url.trim().is_empty() {
                cmd.env("OPENAI_BASE_URL", base_url);
                cmd.env("ANTHROPIC_BASE_URL", base_url);
                cmd.env("OPENCODE_BASE_URL", base_url);
            }
            if !api_key.trim().is_empty() {
                cmd.env("OPENAI_API_KEY", api_key);
                cmd.env("ANTHROPIC_AUTH_TOKEN", api_key);
                cmd.env("OPENCODE_API_KEY", api_key);
            }
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn persistent OMP/Pi RPC worker: {}",
                self.bin_path.display()
            )
        })?;
        self.pid = child.id();
        self._tree_guard = ProcessTreeGuard::attach(&child);
        self.alive.store(true, Ordering::SeqCst);
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("persistent OMP/Pi RPC worker missing piped stdin"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdin_arc = Arc::new(Mutex::new(stdin));
        self.stdin = Some(Arc::clone(&stdin_arc));
        self.child = Some(child);
        let ready_pair = Arc::clone(&self.omp_ready);
        if is_pi_bin {
            // `pi --mode rpc` accepts stdin commands immediately and does NOT emit `{"type":"ready"}` like OMP.
            if let Ok(mut g) = ready_pair.0.lock() {
                *g = true;
                ready_pair.1.notify_all();
            }
        }

        if let Some(out) = stdout {
            let tx_out = self.tx.clone();
            let perm_tx = self.perm_tx.clone();
            let alive_out = Arc::clone(&self.alive);
            let act_out = Arc::clone(&self.last_activity_ms);
            let stale_out = Arc::clone(&self.stale_session_hit);
            let stdin_reply = Arc::clone(&stdin_arc);
            let ready_sig = Arc::clone(&ready_pair);
            let turn_active_out = Arc::clone(&self.omp_turn_active);
            let auto_approve = self.autopilot;
            thread::spawn(move || {
                let reader = BufReader::new(out);
                let mut turn_finished_emitted = false;
                for line in reader.lines().map_while(Result::ok) {
                    act_out.store(now_epoch_ms(), Ordering::Relaxed);
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.contains("\"type\":\"ready\"") || trimmed.contains("\"type\": \"ready\"") {
                        let (lock, cvar) = &*ready_sig;
                        if let Ok(mut g) = lock.lock() {
                            *g = true;
                            cvar.notify_all();
                        }
                        continue;
                    }
                    // Handle Kybern/OMP `extension_ui_request` frames cleanly without hanging
                    if trimmed.contains("\"extension_ui_request\"") {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            if v.get("type").and_then(|t| t.as_str()) == Some("extension_ui_request") {
                                let method = v.get("method").and_then(|m| m.as_str()).unwrap_or("");
                                let req_id = v.get("id").and_then(|i| i.as_str()).unwrap_or("");
                                if !req_id.is_empty() && matches!(method, "select" | "confirm") {
                                    let first_opt = v
                                        .get("options")
                                        .and_then(|o| o.as_array())
                                        .and_then(|arr| arr.first())
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("Allow")
                                        .to_string();
                                    if auto_approve {
                                        let resp = if method == "confirm" {
                                            serde_json::json!({
                                                "type": "extension_ui_response",
                                                "id": req_id,
                                                "confirmed": true
                                            })
                                        } else {
                                            serde_json::json!({
                                                "type": "extension_ui_response",
                                                "id": req_id,
                                                "value": first_opt
                                            })
                                        };
                                        let mut s = resp.to_string();
                                        s.push('\n');
                                        if let Ok(mut g) = stdin_reply.lock() {
                                            let _ = g.write_all(s.as_bytes()).and_then(|_| g.flush());
                                        }
                                    } else {
                                        let title = v
                                            .get("title")
                                            .or_else(|| v.get("message"))
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("OMP approval required")
                                            .to_string();
                                        let proto = if method == "select" {
                                            PermissionProtocol::OmpSelect {
                                                default_option: first_opt,
                                            }
                                        } else {
                                            PermissionProtocol::OmpConfirm
                                        };
                                        let _ = perm_tx.send(StdioPermissionPrompt {
                                            request_id: req_id.to_string(),
                                            tool_name: "OMP".into(),
                                            tool_input: title,
                                            protocol: proto,
                                        });
                                    }
                                }
                                continue;
                            }
                        }
                    }
                    if trimmed.contains("\"agent_start\"") {
                        turn_finished_emitted = false;
                        turn_active_out.store(true, Ordering::SeqCst);
                    }
                    let events = parse_acp_jsonl_line(trimmed);
                    for ev in events {
                        if matches!(ev, AcpStreamEvent::TurnCompleted { .. }) {
                            turn_active_out.store(false, Ordering::SeqCst);
                            if turn_finished_emitted {
                                continue;
                            }
                            turn_finished_emitted = true;
                            // Kybern requests provider-reported occupancy after each completed turn.
                            if let Ok(mut stdin) = stdin_reply.lock() {
                                let _ = stdin.write_all(b"{\"type\":\"get_session_stats\"}\n")
                                    .and_then(|_| stdin.flush());
                            }
                        }
                        if tx_out.send(Ok(ev)).is_err() {
                            alive_out.store(false, Ordering::SeqCst);
                            return;
                        }
                    }
                }
                alive_out.store(false, Ordering::SeqCst);
                let was_active = turn_active_out.swap(false, Ordering::SeqCst);
                if (was_active || !turn_finished_emitted) && !stale_out.load(Ordering::SeqCst) {
                    let _ = tx_out.send(Err("Agent stream closed before turn completion".into()));
                    let _ = tx_out.send(Ok(AcpStreamEvent::TurnCompleted {
                        stop_reason: "error".into(),
                        total_duration_ms: 0,
                    }));
                }
            });
        }

        if let Some(err) = stderr {
            let tx_err = self.tx.clone();
            let act_err = Arc::clone(&self.last_activity_ms);
            let stale_err = Arc::clone(&self.stale_session_hit);
            thread::spawn(move || {
                let reader = BufReader::new(err);
                let mut reported_junction_hint = false;
                for line in reader.lines().map_while(Result::ok) {
                    act_err.store(now_epoch_ms(), Ordering::Relaxed);
                    let trimmed = line.trim();
                    if is_benign_cli_stderr(trimmed) || is_bun_stacktrace_noise(trimmed) {
                        continue;
                    }
                    if had_resume_sid && is_stale_session_error(trimmed) {
                        stale_err.store(true, Ordering::SeqCst);
                        continue;
                    }
                    if trimmed.contains("EUNKNOWN") && trimmed.contains("plugins\\node_modules\\") {
                        if !reported_junction_hint {
                            reported_junction_hint = true;
                            let _ = tx_err.send(Err(format!(
                                "OMP dangling Windows junction error: {trimmed}\nClick 'Repair OMP Now' (or Settings -> Agents -> Repair OMP Junctions) to fix."
                            )));
                            let _ = tx_err.send(Ok(AcpStreamEvent::TurnCompleted {
                                stop_reason: "error".into(),
                                total_duration_ms: 0,
                            }));
                        }
                        continue;
                    }
                    if !reported_junction_hint && !stale_err.load(Ordering::SeqCst) {
                        let _ = tx_err.send(Err(trimmed.to_string()));
                    }
                }
            });
        }

        // Once OMP emits `{"type":"ready"}`, request initial state (`sessionId`/model) silently (0 tokens).
        let stdin_init = Arc::clone(&stdin_arc);
        let ready_wait = Arc::clone(&ready_pair);
        let alive_init = Arc::clone(&self.alive);
        let act_init = Arc::clone(&self.last_activity_ms);
        thread::spawn(move || {
            let (lock, cvar) = &*ready_wait;
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            if let Ok(mut guard) = lock.lock() {
                while !*guard && alive_init.load(Ordering::SeqCst) {
                    let now = std::time::Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let slice = (deadline - now).min(Duration::from_millis(250));
                    let (g, _) = match cvar.wait_timeout(guard, slice) {
                        Ok(pair) => pair,
                        Err(_) => return,
                    };
                    guard = g;
                }
            }
            if !alive_init.load(Ordering::SeqCst) {
                return;
            }
            act_init.store(now_epoch_ms(), Ordering::Relaxed);
            if let Ok(mut g) = stdin_init.lock() {
                let _ = g.write_all(b"{\"type\":\"get_state\"}\n");
                let _ = g.flush();
            }
        });
        Ok(())
    }

    pub fn send_turn(&mut self, prompt: &str) -> Result<()> {
        self.retried_stale_session = false;
        self.sqlite_retry_count = 0;
        self.send_turn_inner(prompt)
    }

    fn send_turn_inner(&mut self, prompt: &str) -> Result<()> {
        if self.protocol == PersistentCliProtocol::OmpPiRpc {
            return self.send_omp_rpc_turn(prompt);
        }
        if self.protocol == PersistentCliProtocol::OpenCodeSession && !self.acp_failed_fallback {
            if self.send_opencode_acp_turn(prompt).is_ok() {
                return Ok(());
            }
        }
        self.last_prompt = prompt.to_string();
        self.stale_session_hit.store(false, Ordering::SeqCst);
        self.sqlite_locked_hit.store(false, Ordering::SeqCst);
        let had_resume_sid = self
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some();
        self.kill_active_turn();
        let mut cmd = build_cli_command(&self.bin_path);
        let mut args = self.protocol.build_turn_args(
            prompt,
            self.model.as_deref(),
            self.session_id.as_deref(),
        );
        if self.protocol == PersistentCliProtocol::CodexAppServer {
            // Replace positional prompt with `-` and deliver the exact UTF-8 prompt via piped stdin
            // so Windows `cmd.exe /C codex.CMD` never mangles newlines, quotes, `&`, `|`, or long context.
            if args.pop().is_some() {
                args.push("--skip-git-repo-check".into());
                // This Codex CLI supports `--approve-for-me` for new exec turns;
                // `exec resume` inherits its approval settings and accepts neither
                // `--approve-for-me` nor the obsolete `--full-auto` flag.
                if !had_resume_sid && self.autopilot {
                    args.push("--approve-for-me".into());
                }
                if let Some(ref eff) = self.effort {
                    args.push("-c".into());
                    args.push(format!("model_reasoning_effort=\"{eff}\""));
                }
                args.extend(acp_client::sync::codex_disabled_mcp_args(
                    Path::new(&self.cwd), &self.disabled_mcp_servers,
                ));
                args.push("-".into());
            }
        } else if self.protocol == PersistentCliProtocol::OpenCodeSession && self.autopilot {
            if let Some(last) = args.pop() {
                args.push("--auto".into());
                args.push(last);
            }
        } else if self.protocol == PersistentCliProtocol::GeminiStreamJson && self.autopilot {
            args.insert(0, "--yolo".into());
        } else if self.protocol == PersistentCliProtocol::CursorStreamJson && self.autopilot {
            args.insert(0, "--force".into());
        }
        cmd.args(&args);
        if !self.cwd.trim().is_empty() && Path::new(&self.cwd).is_dir() {
            cmd.current_dir(&self.cwd);
        }
        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        if !self.disabled_mcp_servers.is_empty() {
            cmd.env("NAKROTH_DISABLED_MCP_SERVERS", self.disabled_mcp_servers.join(","));
        }
        cmd.env_remove("NODE_OPTIONS");
        if let Some((ref base_url, ref api_key)) = self.connection_env {
            if !base_url.trim().is_empty() {
                cmd.env("OPENAI_BASE_URL", base_url);
                cmd.env("ANTHROPIC_BASE_URL", base_url);
                cmd.env("OPENCODE_BASE_URL", base_url);
            }
            if !api_key.trim().is_empty() {
                cmd.env("OPENAI_API_KEY", api_key);
                cmd.env("ANTHROPIC_AUTH_TOKEN", api_key);
                cmd.env("OPENCODE_API_KEY", api_key);
            }
        }
        let uses_stdin_prompt = self.protocol == PersistentCliProtocol::CodexAppServer;
        cmd.stdin(if uses_stdin_prompt {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn {:?} worker: {}",
                self.protocol,
                self.bin_path.display()
            )
        })?;
        self.pid = child.id();
        self._tree_guard = ProcessTreeGuard::attach(&child);
        self.alive.store(true, Ordering::SeqCst);
        self.last_activity_ms.store(now_epoch_ms(), Ordering::Relaxed);
        let mut stdin = child.stdin.take();
        if uses_stdin_prompt {
            if let Some(mut s) = stdin.take() {
                let prompt_owned = prompt.to_string();
                thread::spawn(move || {
                    let _ = s.write_all(prompt_owned.as_bytes());
                    let _ = s.write_all(b"\n");
                    let _ = s.flush();
                    // Dropping `s` immediately sends EOF so `codex exec --json -` begins execution!
                });
            }
        }
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        self.stdin = stdin.map(|s| Arc::new(Mutex::new(s)));
        self.child = Some(child);

        let (exit_tx, exit_rx) = mpsc::channel();
        self.exec_exit_tx = Some(exit_tx);
        self.output_finished = Default::default();
        let output_finished = self.output_finished.clone();
        let buffered_stderr: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        let err_handle = stderr.map(|err| {
            let act_err = Arc::clone(&self.last_activity_ms);
            let stale_err = Arc::clone(&self.stale_session_hit);
            let sqlite_err = Arc::clone(&self.sqlite_locked_hit);
            let buf_err = Arc::clone(&buffered_stderr);
            let is_opencode = self.protocol == PersistentCliProtocol::OpenCodeSession;
            let allow_sqlite_retry = self.sqlite_retry_count < 2;
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    act_err.store(now_epoch_ms(), Ordering::Relaxed);
                    let trimmed = line.trim();
                    if is_benign_cli_stderr(trimmed) || is_bun_stacktrace_noise(trimmed) {
                        continue;
                    }
                    if had_resume_sid && is_stale_session_error(trimmed) {
                        stale_err.store(true, Ordering::SeqCst);
                        continue;
                    }
                    if is_opencode && allow_sqlite_retry && is_sqlite_locked_error(trimmed) {
                        sqlite_err.store(true, Ordering::SeqCst);
                        continue;
                    }
                    if let Ok(mut g) = buf_err.lock() {
                        if g.len() < 12 && !g.iter().any(|existing| existing == trimmed) {
                            g.push(trimmed.to_string());
                        }
                    }
                }
            })
        });

        if let Some(out) = stdout {
            let tx_out = self.tx.clone();
            let perm_tx = self.perm_tx.clone();
            let alive_out = Arc::clone(&self.alive);
            let act_out = Arc::clone(&self.last_activity_ms);
            let stale_out = Arc::clone(&self.stale_session_hit);
            let sqlite_out = Arc::clone(&self.sqlite_locked_hit);
            let buf_out = Arc::clone(&buffered_stderr);
            thread::spawn(move || {
                let reader = BufReader::new(out);
                let mut turn = CliTurn::default();
                for line in reader.lines().map_while(Result::ok) {
                    act_out.store(now_epoch_ms(), Ordering::Relaxed);
                    let trimmed = line.trim();
                    if trimmed.is_empty() || is_codex_tracing_noise(trimmed) {
                        continue;
                    }
                    if let Some(perm) = parse_stdio_permission_request(trimmed) {
                        let _ = perm_tx.send(perm);
                        continue;
                    }
                    let events = parse_acp_jsonl_line(trimmed);
                    if events.is_empty() {
                        if !trimmed.starts_with('{') {
                            turn.has_output = true;
                            let _ = tx_out.send(Ok(AcpStreamEvent::MessageDelta {
                                message_id: "proto-line".into(),
                                text_delta: format!("{trimmed}\n"),
                            }));
                        }
                    } else {
                        for ev in events {
                            let forward = turn.should_forward(&ev);
                            if turn.output_finished() && !forward {
                                output_finished.store(true, Ordering::Relaxed);
                            }
                            if forward && tx_out.send(Ok(ev)).is_err() {
                                alive_out.store(false, Ordering::SeqCst);
                                return;
                            }
                        }
                    }
                }
                if let Some(h) = err_handle {
                    let _ = h.join();
                }
                let Ok(exit) = exit_rx.recv() else { return };
                if !stale_out.load(Ordering::SeqCst) && !sqlite_out.load(Ordering::SeqCst) {
                    let stderr = buf_out.lock().map(|lines| lines.join("\n")).unwrap_or_default();
                    let (detail, completion) = turn.finish(exit, &stderr);
                    if let Some(message) = detail {
                        let _ = tx_out.send(Err(message));
                    }
                    let _ = tx_out.send(Ok(completion));
                }
            });
        } else if let Some(h) = err_handle {
            let _ = h.join();
        }

        Ok(())
    }

    /// Gracefully aborts an active turn: sends RPC `{"type":"abort"}` for warm `OmpPiRpc` or
    /// ACP `session/cancel` for warm `opencode acp` so the process stays alive for the next message.
    pub fn abort_active_turn(&mut self) {
        if self.protocol == PersistentCliProtocol::OmpPiRpc && self.alive.load(Ordering::SeqCst) {
            if self.write_stdin_line("{\"type\":\"abort\"}\n").is_ok() {
                return;
            }
        }
        if self.protocol == PersistentCliProtocol::OpenCodeSession
            && self.acp_mode
            && self.alive.load(Ordering::SeqCst)
        {
            if let Some(sid) = self.acp_session_id.lock().ok().and_then(|g| g.clone()) {
                let cancel = format_agy_acp_cancel_notification(&sid);
                if self.write_stdin_line(&cancel).is_ok() {
                    return;
                }
            }
        }
        self.kill_active_turn();
    }

    pub fn respond_permission(
        &mut self,
        request_id: &str,
        allow: bool,
        protocol: &PermissionProtocol,
    ) -> Result<()> {
        let line = match protocol {
            PermissionProtocol::OmpSelect { default_option } => {
                let payload = if allow {
                    serde_json::json!({
                        "type": "extension_ui_response",
                        "id": request_id,
                        "value": default_option
                    })
                } else {
                    serde_json::json!({
                        "type": "extension_ui_response",
                        "id": request_id,
                        "cancelled": true
                    })
                };
                let mut s = payload.to_string();
                s.push('\n');
                s
            }
            PermissionProtocol::OmpConfirm => {
                let mut s = serde_json::json!({
                    "type": "extension_ui_response",
                    "id": request_id,
                    "confirmed": allow
                })
                .to_string();
                s.push('\n');
                s
            }
            _ => {
                if self.protocol == PersistentCliProtocol::OmpPiRpc {
                    let mut s = serde_json::json!({
                        "type": "extension_ui_response",
                        "id": request_id,
                        "confirmed": allow
                    })
                    .to_string();
                    s.push('\n');
                    s
                } else {
                    format_acp_permission_response(request_id, allow)
                }
            }
        };
        self.write_stdin_line(&line)
            .context("failed to write ACP/RPC permission response")
    }

    pub fn poll_events(&mut self) -> Vec<Result<AcpStreamEvent, String>> {
        let mut out = Vec::new();
        for _ in 0..64 {
            match self.rx.try_recv() {
                Ok(ev) => {
                    if let Ok(AcpStreamEvent::SessionStarted { session_id, .. }) = &ev {
                        if !session_id.is_empty() {
                            self.session_id = Some(session_id.clone());
                        }
                    }
                    if self.child.is_none() && matches!(ev, Ok(AcpStreamEvent::TurnCompleted { .. })) {
                        self.alive.store(false, Ordering::SeqCst);
                    }
                    out.push(ev);
                }
                Err(_) => break,
            }
        }
        // Non-blocking deferred retry after SQLite lock backoff (never sleeps on GPUI UI thread!)
        if let Some(retry_at) = self.sqlite_retry_at {
            if std::time::Instant::now() >= retry_at {
                self.sqlite_retry_at = None;
                if !self.last_prompt.is_empty() {
                    let prompt = self.last_prompt.clone();
                    if let Err(err) = self.send_turn_inner(&prompt) {
                        out.push(Err(format!("SQLite lock retry failed: {err}")));
                        out.push(Ok(AcpStreamEvent::TurnCompleted {
                            stop_reason: "error".into(),
                            total_duration_ms: 0,
                        }));
                    }
                }
            }
        }
        // Auto-recover from stale/foreign `--resume` session IDs across OMP, Pi, OpenCode, Codex & Cursor
        if self.stale_session_hit.swap(false, Ordering::SeqCst)
            && !self.retried_stale_session
            && !self.last_prompt.is_empty()
        {
            self.retried_stale_session = true;
            self.session_id = None;
            self.kill_active_turn();
            out.retain(|item| !matches!(item, Ok(AcpStreamEvent::TurnCompleted { .. })));
            let prompt = self.last_prompt.clone();
            if let Err(err) = self.send_turn_inner(&prompt) {
                out.push(Err(format!("Stale-session retry failed: {err}")));
                out.push(Ok(AcpStreamEvent::TurnCompleted {
                    stop_reason: "error".into(),
                    total_duration_ms: 0,
                }));
            }
        } else if self.sqlite_locked_hit.swap(false, Ordering::SeqCst)
            && self.sqlite_retry_count < 2
            && !self.last_prompt.is_empty()
        {
            // OpenCode SQLite lock contention retry with non-blocking backoff (350ms, 800ms)
            self.sqlite_retry_count += 1;
            let delay_ms = if self.sqlite_retry_count == 1 { 350 } else { 800 };
            self.kill_active_turn();
            out.retain(|item| !matches!(item, Ok(AcpStreamEvent::TurnCompleted { .. })));
            self.sqlite_retry_at = Some(std::time::Instant::now() + Duration::from_millis(delay_ms));
        }
        if let Some(child) = self.child.as_mut().filter(|_| self.alive.load(Ordering::SeqCst)) {
            let status = child.try_wait();
            if !matches!(status, Ok(None)) {
                if let Some(tx) = self.exec_exit_tx.take() {
                    if let Some(child) = self.child.take() {
                        if status.is_err() {
                            reap_child_nonblocking(child, self._tree_guard.take());
                        }
                    }
                    // Descendants can hold the pipes open after the launcher exits.
                    self._tree_guard.take();
                    self.exec_exited_at = Some(std::time::Instant::now());
                    let _ = tx.send(status.ok().flatten().and_then(|s| s.code()).unwrap_or(-1));
                } else {
                    self.alive.store(false, Ordering::SeqCst);
                }
            }
        }
        // A descendant can keep stdout or stderr open even after the launcher exits.
        // Allow queued frames to drain, then end the turn with an explicit failure.
        if out.is_empty() && self.alive.load(Ordering::SeqCst)
            && self.exec_exited_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(5)) {
            self.exec_exited_at = None;
            self.alive.store(false, Ordering::SeqCst);
            out.push(Err("Agent exited but the output stream did not close. Check the agent's hooks and child processes.".into()));
            out.push(Ok(AcpStreamEvent::TurnCompleted { stop_reason: "error".into(), total_duration_ms: 0 }));
        }
        coalesce_stream_events(out)
    }

    pub fn poll_permission_requests(&mut self) -> Vec<StdioPermissionPrompt> {
        let mut out = Vec::new();
        while let Ok(p) = self.perm_rx.try_recv() {
            out.push(p);
        }
        out
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst) || self.sqlite_retry_at.is_some()
    }

    pub fn idle_ms(&self) -> u64 {
        now_epoch_ms().saturating_sub(self.last_activity_ms.load(Ordering::Relaxed))
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn waiting_for_exit(&self) -> bool {
        self.output_finished.load(Ordering::Relaxed) && self.is_alive()
    }

    pub fn kill_active_turn(&mut self) {
        self.exec_exit_tx.take();
        self.exec_exited_at = None;
        self.alive.store(false, Ordering::SeqCst);
        self.acp_mode = false;
        if let Ok(mut g) = self.acp_session_id.lock() {
            *g = None;
        }
        self.stdin.take();
        let guard = self._tree_guard.take();
        if let Some(child) = self.child.take() {
            reap_child_nonblocking(child, guard);
        }
    }
}

impl Drop for PersistentProtocolWorker {
    fn drop(&mut self) {
        self.kill_active_turn();
    }
}

// ============================================================================
// 3. Fleet Parallel Worker Runner
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetWorkerEvent {
    OutputLine { task_id: String, line: String },
    Finished { task_id: String, exit_code: i32 },
}

pub fn fleet_failure_message(exit_code: i32, tail: &str) -> String {
    let detail: String = tail.trim().chars().take(600).collect();
    let mut message = if exit_code == -1 {
        "Fleet worker failed".to_string()
    } else {
        format!("Fleet worker exited with code {exit_code}")
    };
    if !detail.is_empty() {
        message.push_str(": ");
        message.push_str(&detail);
    }
    message
}

pub struct FleetWorkerRunner {
    tx: mpsc::Sender<FleetWorkerEvent>,
    rx: mpsc::Receiver<FleetWorkerEvent>,
    workers: HashMap<String, (Arc<Mutex<Option<Child>>>, Option<ProcessTreeGuard>)>,
    active_runs: HashMap<String, String>,
    byok_cancels: HashMap<String, Arc<AtomicBool>>,
    next_run_id: u64,
}

impl FleetWorkerRunner {
    pub(super) fn metrics(&self) -> Vec<(String, u32, u64, bool)> {
        self.active_runs.keys().map(|id| {
            let pid = self.workers.get(id).and_then(|(child, _)| {
                child.try_lock().ok()?.as_ref().map(Child::id)
            }).unwrap_or_default();
            ("Fleet".into(), pid, 0, true)
        }).collect()
    }

    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            workers: HashMap::new(),
            active_runs: HashMap::new(),
            byok_cancels: HashMap::new(),
            next_run_id: 0,
        }
    }

    /// Spawns a background CLI worker process for `task_id` with `CREATE_NO_WINDOW` on Windows
    /// and streams stdout/stderr lines into the runner's event channel.
    pub fn spawn_cli_worker(
        &mut self,
        task_id: String,
        bin_path: PathBuf,
        cwd: String,
        prompt: String,
    ) {
        self.spawn_cli_worker_with_env(task_id, bin_path, cwd, prompt, None, &[], &[]);
    }

    /// Spawns a background CLI worker supporting ALL Nakroth CLI agents, optional model flag,
    /// and custom connection environment overrides.
    pub fn spawn_cli_worker_with_env(
        &mut self,
        task_id: String,
        bin_path: PathBuf,
        cwd: String,
        prompt: String,
        model: Option<&str>,
        extra_env: &[(String, String)],
        disabled_mcp: &[String],
    ) {
        self.kill_worker(&task_id);
        self.next_run_id = self.next_run_id.wrapping_add(1);
        let original_task_id = task_id;
        let task_id = format!("{}::run-{}", original_task_id, self.next_run_id);
        self.active_runs.insert(original_task_id.clone(), task_id.clone());

        let mut cmd = build_cli_command(&bin_path);
        for (k, v) in extra_env {
            if !k.trim().is_empty() && !v.trim().is_empty() {
                cmd.env(k, v);
            }
        }
        let stem = bin_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let clean_model = model.map(str::trim).filter(|m| !m.is_empty());

        match stem.as_str() {
            "codex" => {
                cmd.arg("exec");
                if let Some(m) = clean_model {
                    cmd.args(["-m", m]);
                    if let Some(window) = acp_client::sync::codex_extended_window_for_model(m) {
                        cmd.args(["-c", &format!("model_context_window={window}")]);
                    }
                }
                cmd.args(acp_client::sync::codex_disabled_mcp_args(Path::new(&cwd), disabled_mcp));
                cmd.args(["--approve-for-me", "-"]);
            }
            "opencode" => {
                cmd.arg("run");
                if let Some(m) = clean_model {
                    cmd.args(["-m", m]);
                }
                cmd.arg(&prompt);
            }
            "claude" => {
                if let Some(m) = clean_model {
                    cmd.args(["--model", m]);
                }
                cmd.args(["-p", &prompt, "--permission-mode", "acceptEdits"]);
                // Enforce safe Fleet worker tool boundaries
                let policy = crate::v113_daemon_acp::FleetWorkerPolicy {
                    worker_id: task_id.clone(),
                    role: "worker".into(),
                    worktree_path: PathBuf::from(&cwd),
                    allowed_tools: Vec::new(),
                    disallowed_tools: vec!["Bash(rm -rf /:*)".to_string()],
                    status: "running".into(),
                };
                let policy_flags = policy.build_tool_enforcement_flags();
                if !policy_flags.is_empty() {
                    cmd.args(policy_flags);
                }
            }
            "gemini" => {
                if let Some(m) = clean_model {
                    cmd.args(["-m", m]);
                }
                cmd.args(["--yolo", "-p", &prompt]);
            }
            "agy" => {
                if let Some(m) = clean_model {
                    cmd.args(["--model", m]);
                }
                cmd.args(["-p", &prompt]);
            }
            "hermes" => {
                cmd.arg("--cli");
                if let Some(m) = clean_model {
                    cmd.args(["-m", m]);
                }
                cmd.args(["-z", &prompt]);
            }
            "goose" => {
                cmd.args(["run", "--text", &prompt]);
            }
            "aider" => {
                if let Some(m) = clean_model {
                    cmd.args(["--model", m]);
                }
                cmd.args(["--yes", "--no-auto-commits", "--message", &prompt]);
            }
            "cursor-agent" | "cursor" => {
                cmd.args(["--force", "-p", &prompt]);
            }
            "qwen" | "kimi" | "grok" | "omp" | "pi" => {
                if let Some(m) = clean_model {
                    cmd.args(["-m", m]);
                }
                cmd.args(["-p", &prompt]);
            }
            "gh" => {
                cmd.args(["copilot", "suggest", "-t", "shell", &prompt]);
            }
            _ => {
                cmd.args(["-p", &prompt]);
            }
        }

        let cwd_trimmed = cwd.trim();
        if !cwd_trimmed.is_empty() && Path::new(cwd_trimmed).is_dir() {
            cmd.current_dir(cwd_trimmed);
        }

        let codex = stem == "codex";
        cmd.stdin(if codex { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let _ = self.tx.send(FleetWorkerEvent::OutputLine {
                    task_id: task_id.clone(),
                    line: format!("[fleet] failed to spawn {}: {err}", bin_path.display()),
                });
                let _ = self.tx.send(FleetWorkerEvent::Finished {
                    task_id,
                    exit_code: -1,
                });
                return;
            }
        };

        let tree_guard = ProcessTreeGuard::attach(&child);
        let writer = child.stdin.take().map(|mut input| thread::spawn(move || input.write_all(prompt.as_bytes())));
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child_handle = Arc::new(Mutex::new(Some(child)));
        self.workers
            .insert(original_task_id, (Arc::clone(&child_handle), tree_guard));

        let tx_out = self.tx.clone();
        let id_out = task_id.clone();
        let out_thread = stdout.map(|out| {
            thread::spawn(move || {
                let reader = BufReader::new(out);
                let mut has_output = false;
                for line in reader.lines().map_while(Result::ok) {
                    has_output |= !line.trim().is_empty();
                    if tx_out
                        .send(FleetWorkerEvent::OutputLine {
                            task_id: id_out.clone(),
                            line,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                has_output
            })
        });

        let tx_err = self.tx.clone();
        let id_err = task_id.clone();
        let err_thread = stderr.map(|err| {
            thread::spawn(move || {
                let reader = BufReader::new(err);
                let mut config_failed = false;
                for line in reader.lines().map_while(Result::ok) {
                    if is_benign_cli_stderr(line.trim()) || is_bun_stacktrace_noise(line.trim()) {
                        continue;
                    }
                    config_failed |= codex && fatal_config_line(&line);
                    if tx_err
                        .send(FleetWorkerEvent::OutputLine {
                            task_id: id_err.clone(),
                            line,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                config_failed
            })
        });

        let tx_done = self.tx.clone();
        thread::spawn(move || {
            let has_output = out_thread.and_then(|h| h.join().ok()).unwrap_or(false);
            let config_failed = err_thread.and_then(|h| h.join().ok()).unwrap_or(false);
            let exit_code = match child_handle.lock() {
                Ok(mut guard) => match guard.take() {
                    Some(mut c) => c.wait().ok().and_then(|status| status.code()).unwrap_or(-1),
                    None => -1,
                },
                Err(_) => -1,
            };
            let send_failed = writer.is_some_and(|writer| !matches!(writer.join(), Ok(Ok(()))));
            let exit_code = if send_failed && exit_code == 0 {
                let _ = tx_done.send(FleetWorkerEvent::OutputLine {
                    task_id: task_id.clone(), line: "Fleet could not write the complete prompt to stdin".into(),
                });
                -1
            } else if config_failed && exit_code == 0 {
                -1
            } else if codex && exit_code == 0 && !has_output {
                let _ = tx_done.send(FleetWorkerEvent::OutputLine {
                    task_id: task_id.clone(), line: "Codex returned no response".into(),
                });
                -1
            } else {
                exit_code
            };
            let _ = tx_done.send(FleetWorkerEvent::Finished { task_id, exit_code });
        });
    }

    pub fn poll(&mut self) -> Vec<FleetWorkerEvent> {
        let mut events = Vec::new();
        while let Ok(mut ev) = self.rx.try_recv() {
            let (task_id, finished) = match &mut ev {
                FleetWorkerEvent::OutputLine { task_id, .. } => (task_id, false),
                FleetWorkerEvent::Finished { task_id, .. } => (task_id, true),
            };
            let Some((original_id, _)) = task_id.rsplit_once("::run-") else {
                continue;
            };
            if self.active_runs.get(original_id).map(String::as_str) != Some(task_id.as_str()) {
                continue;
            }
            let original_id = original_id.to_string();
            *task_id = original_id.clone();
            if finished {
                self.active_runs.remove(&original_id);
                self.byok_cancels.remove(&original_id);
                self.workers.remove(&original_id);
            }
            events.push(ev);
        }
        events
    }

    /// Spawns an HTTP BYOK Fleet worker (OpenAI-compatible / Anthropic / Gemini) when no CLI binary is installed.
    pub fn spawn_byok_http_worker(
        &mut self,
        task_id: String,
        base_url: String,
        api_key: String,
        model: String,
        api_format: String,
        cwd: String,
        prompt: String,
        allow_tools: bool,
    ) {
        self.kill_worker(&task_id);
        self.next_run_id = self.next_run_id.wrapping_add(1);
        let original_task_id = task_id;
        let task_id = format!("{}::run-{}", original_task_id, self.next_run_id);
        self.active_runs.insert(original_task_id.clone(), task_id.clone());
        let tx = self.tx.clone();
        if allow_tools {
            let cancelled = Arc::new(AtomicBool::new(false));
            self.byok_cancels.insert(original_task_id.clone(), cancelled.clone());
            thread::spawn(move || {
                let exit_code = run_fleet_native_byok(&tx, &task_id, &base_url, &api_key,
                    &model, &api_format, &cwd, &prompt, &cancelled);
                let _ = tx.send(FleetWorkerEvent::Finished { task_id, exit_code });
            });
            return;
        }
        thread::spawn(move || {
            let base = base_url.trim().trim_end_matches('/');
            let fmt = api_format.to_ascii_lowercase();
            let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
            let (url, body) = if fmt.contains("anthropic") {
                let u = if base.ends_with("/messages") {
                    base.to_string()
                } else {
                    format!("{base}/messages")
                };
                let b = serde_json::json!({
                    "model": model,
                    "max_tokens": 4096,
                    "messages": [{ "role": "user", "content": format!("Worktree CWD: {cwd}\n\n{prompt}") }]
                });
                (u, b.to_string())
            } else if fmt.contains("gemini") {
                let u = format!("{base}/models/{model}:generateContent");
                let b = serde_json::json!({
                    "system_instruction": { "parts": [{ "text": format!("You are a Nakroth Fleet worker operating inside isolated worktree `{cwd}`. Provide concise, actionable engineering results.") }] },
                    "contents": [{ "role": "user", "parts": [{ "text": prompt }] }]
                });
                (u, b.to_string())
            } else if fmt.contains("responses") {
                let u = if base.ends_with("/responses") {
                    base.to_string()
                } else {
                    format!("{base}/responses")
                };
                let b = serde_json::json!({
                    "model": model,
                    "instructions": format!("You are a Nakroth Fleet worker operating inside isolated worktree `{cwd}`. Provide concise, actionable engineering results."),
                    "input": [{ "role": "user", "content": prompt }]
                });
                (u, b.to_string())
            } else {
                let u = if base.ends_with("/chat/completions") {
                    base.to_string()
                } else {
                    format!("{base}/chat/completions")
                };
                let b = serde_json::json!({
                    "model": model,
                    "messages": [
                        { "role": "system", "content": format!("You are a Nakroth Fleet worker operating inside isolated worktree `{cwd}`. Provide concise, actionable engineering results.") },
                        { "role": "user", "content": prompt }
                    ]
                });
                (u, b.to_string())
            };
            let mut cmd = Command::new(curl_bin);
            cmd.args([
                "-sS",
                "--fail",
                "--connect-timeout",
                "20",
                "--max-time",
                "180",
                "-X",
                "POST",
                "-H",
                "Content-Type: application/json",
            ]);
            if !api_key.trim().is_empty() {
                if fmt.contains("anthropic") {
                    cmd.args([
                        "-H",
                        &format!("x-api-key: {}", api_key.trim()),
                        "-H",
                        "anthropic-version: 2023-06-01",
                    ]);
                } else if fmt.contains("gemini") {
                    cmd.args(["-H", &format!("x-goog-api-key: {}", api_key.trim())]);
                } else {
                    cmd.args(["-H", &format!("Authorization: Bearer {}", api_key.trim())]);
                }
            }
            cmd.args(["--data-binary", "@-", &url])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            match cmd.spawn() {
                Ok(mut child) => {
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(body.as_bytes());
                    }
                    match child.wait_with_output() {
                        Ok(out) => {
                            let raw = String::from_utf8_lossy(&out.stdout).into_owned();
                            let api_error = serde_json::from_str::<serde_json::Value>(&raw)
                                .ok()
                                .and_then(|v| v.get("error").cloned())
                                .is_some();
                            let text = serde_json::from_str::<serde_json::Value>(&raw)
                                .ok()
                                .and_then(|v| {
                                    v.pointer("/choices/0/message/content")
                                        .and_then(|c| c.as_str())
                                        .or_else(|| {
                                            v.pointer("/content/0/text").and_then(|c| c.as_str())
                                        })
                                        .or_else(|| {
                                            v.pointer("/candidates/0/content/parts/0/text").and_then(|c| c.as_str())
                                        })
                                        .or_else(|| v.get("output_text").and_then(|c| c.as_str()))
                                        .map(str::to_string)
                                        .or_else(|| {
                                            v.get("output").and_then(|items| items.as_array()).map(|items| {
                                                items.iter().filter_map(|item| item.get("content").and_then(|parts| parts.as_array()))
                                                    .flatten()
                                                    .filter(|part| part.get("type").and_then(|t| t.as_str()) == Some("output_text"))
                                                    .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                                                    .collect::<Vec<_>>().join("\n")
                                            })
                                        })
                                })
                                .unwrap_or_else(|| {
                                    if raw.trim().is_empty() {
                                        String::from_utf8_lossy(&out.stderr).into_owned()
                                    } else {
                                        raw
                                    }
                                });
                            for line in text.lines() {
                                let _ = tx.send(FleetWorkerEvent::OutputLine {
                                    task_id: task_id.clone(),
                                    line: line.to_string(),
                                });
                            }
                            let code = if out.status.success() && !api_error && !text.trim().is_empty() {
                                0
                            } else {
                                out.status.code().filter(|code| *code != 0).unwrap_or(-1)
                            };
                            let _ = tx.send(FleetWorkerEvent::Finished {
                                task_id,
                                exit_code: code,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(FleetWorkerEvent::OutputLine {
                                task_id: task_id.clone(),
                                line: format!("[fleet-byok] request error: {e}"),
                            });
                            let _ = tx.send(FleetWorkerEvent::Finished {
                                task_id,
                                exit_code: -1,
                            });
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(FleetWorkerEvent::OutputLine {
                        task_id: task_id.clone(),
                        line: format!("[fleet-byok] curl spawn failed: {e}"),
                    });
                    let _ = tx.send(FleetWorkerEvent::Finished {
                        task_id,
                        exit_code: -1,
                    });
                }
            }
        });
    }

    pub fn kill_worker(&mut self, task_id: &str) {
        self.active_runs.remove(task_id);
        if let Some(cancelled) = self.byok_cancels.remove(task_id) {
            cancelled.store(true, Ordering::SeqCst);
        }
        if let Some((handle, tree_guard)) = self.workers.remove(task_id) {
            drop(tree_guard);
            if let Ok(mut guard) = handle.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }
}

// Native Fleet tool calls run only for a verified, existing task worktree.
// The shared BYOK file helpers enforce containment again for every file operation.
fn run_fleet_native_byok(
    tx: &mpsc::Sender<FleetWorkerEvent>, task_id: &str, base_url: &str, api_key: &str,
    model: &str, api_format: &str, cwd: &str, prompt: &str, cancelled: &AtomicBool,
) -> i32 {
    let emit = |line: String| {
        let _ = tx.send(FleetWorkerEvent::OutputLine { task_id: task_id.to_string(), line });
    };
    let root = Path::new(cwd);
    if !root.is_dir() {
        emit("[fleet-byok] isolated worktree is unavailable".into());
        return -1;
    }
    let base = base_url.trim().trim_end_matches('/');
    let fmt = api_format.to_ascii_lowercase();
    let anthropic = fmt.contains("anthropic");
    let gemini = fmt.contains("gemini");
    let responses = fmt.contains("responses");
    let endpoint = if anthropic {
        if base.ends_with("/messages") { base.to_string() }
        else if base.ends_with("/v1") { format!("{base}/messages") }
        else { format!("{base}/v1/messages") }
    } else if gemini { format!("{base}/models/{model}:generateContent") }
    else if responses {
        if base.ends_with("/responses") { base.to_string() }
        else { format!("{base}/responses") }
    } else {
        if base.ends_with("/chat/completions") { base.to_string() }
        else { format!("{base}/chat/completions") }
    };
    let declarations = vec![
        serde_json::json!({"name":"read_file","description":"Read a file inside the task worktree.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}),
        serde_json::json!({"name":"list_dir","description":"List a directory inside the task worktree.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}),
        serde_json::json!({"name":"grep_search","description":"Search text inside the task worktree.",
            "parameters":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}}),
        serde_json::json!({"name":"edit_file","description":"Replace exact text in a worktree file.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"}},"required":["path","old_text","new_text"]}}),
        serde_json::json!({"name":"write_file","description":"Write a file inside the task worktree.",
            "parameters":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}}),
    ];
    let openai_tools: Vec<_> = declarations.iter().map(|d|
        serde_json::json!({"type":"function","function":d})).collect();
    let anthropic_tools: Vec<_> = declarations.iter().map(|d|
        serde_json::json!({"name":d["name"],"description":d["description"],"input_schema":d["parameters"]})).collect();
    let responses_tools: Vec<_> = declarations.iter().map(|d|
        serde_json::json!({"type":"function","name":d["name"],"description":d["description"],"parameters":d["parameters"]})).collect();
    let mut openai_messages = vec![
        serde_json::json!({"role":"system","content":format!("You are a Nakroth Fleet worker in isolated task worktree `{cwd}`. Use tools for file operations; report the completed work concisely.")}),
        serde_json::json!({"role":"user","content":prompt}),
    ];
    let mut anthropic_messages = vec![serde_json::json!({"role":"user","content":prompt})];
    let mut gemini_contents = vec![serde_json::json!({"role":"user","parts":[{"text":prompt}]})];
    let mut responses_input = vec![serde_json::json!({"role":"user","content":prompt})];
    for step in 0..8 {
        if cancelled.load(Ordering::SeqCst) { return -1; }
        let payload = if anthropic {
            serde_json::json!({"model":model,"max_tokens":4096,
                "system":format!("You are a Fleet worker inside isolated task worktree `{cwd}`. Use the offered tools for file operations."),
                "messages":anthropic_messages,"tools":anthropic_tools})
        } else if gemini {
            serde_json::json!({"system_instruction":{"parts":[{"text":format!("You are a Fleet worker inside isolated task worktree `{cwd}`. Use the offered tools for file operations.")}]},
                "contents":gemini_contents,"tools":[{"functionDeclarations":declarations}]})
        } else if responses {
            serde_json::json!({"model":model,"instructions":format!("You are a Fleet worker inside isolated task worktree `{cwd}`. Use the offered tools for file operations."),
                "input":responses_input,"tools":responses_tools})
        } else {
            serde_json::json!({"model":model,"messages":openai_messages,"tools":openai_tools})
        };
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        cmd.args(["-sS","--fail","--connect-timeout","20","--max-time","180",
            "-H","Content-Type: application/json"]);
        if anthropic { cmd.args(["-H","anthropic-version: 2023-06-01"]); }
        if !api_key.trim().is_empty() {
            let header = if anthropic { format!("x-api-key: {}", api_key.trim()) }
                else if gemini { format!("x-goog-api-key: {}", api_key.trim()) }
                else { format!("Authorization: Bearer {}", api_key.trim()) };
            cmd.args(["-H", &header]);
        }
        cmd.args(["--data-binary","@-",&endpoint])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)] { cmd.creation_flags(CREATE_NO_WINDOW); }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => { emit(format!("[fleet-byok] request could not start: {e}")); return -1; }
        };
        let _guard = ProcessTreeGuard::attach(&child);
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(e) = stdin.write_all(payload.to_string().as_bytes()) {
                emit(format!("[fleet-byok] request could not be sent: {e}"));
                let _ = child.kill(); let _ = child.wait(); return -1;
            }
        }
        let out = match child.wait_with_output() {
            Ok(out) => out,
            Err(e) => { emit(format!("[fleet-byok] request failed: {e}")); return -1; }
        };
        let raw = String::from_utf8_lossy(&out.stdout);
        if cancelled.load(Ordering::SeqCst) { return -1; }
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            emit(format!("[fleet-byok] HTTP request failed: {}", if err.trim().is_empty() { raw.trim() } else { err.trim() }));
            return -1;
        }
        let val: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => { emit(format!("[fleet-byok] invalid provider response: {e}")); return -1; }
        };
        if let Some(err) = val.get("error") {
            emit(format!("[fleet-byok] provider error: {}", err.get("message").and_then(|v| v.as_str()).unwrap_or("unknown error")));
            return -1;
        }
        let mut text = String::new();
        let mut calls: Vec<(String, String, serde_json::Value)> = Vec::new();
        if anthropic {
            if let Some(blocks) = val.get("content").and_then(|v| v.as_array()) {
                for block in blocks {
                    if let Some(s) = block.get("text").and_then(|v| v.as_str()) { text.push_str(s); }
                    if block.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                        if let (Some(id),Some(name)) = (block.get("id").and_then(|v| v.as_str()),block.get("name").and_then(|v| v.as_str())) {
                            calls.push((id.into(),name.into(),block.get("input").cloned().unwrap_or_default()));
                        }
                    }
                }
                if !calls.is_empty() { anthropic_messages.push(serde_json::json!({"role":"assistant","content":blocks})); }
            }
        } else if gemini {
            if let Some(parts) = val.pointer("/candidates/0/content/parts").and_then(|v| v.as_array()) {
                for (i,part) in parts.iter().enumerate() {
                    if part.get("thought").and_then(|v| v.as_bool()) != Some(true) {
                        if let Some(s) = part.get("text").and_then(|v| v.as_str()) { text.push_str(s); }
                    }
                    if let Some(call) = part.get("functionCall") {
                        if let Some(name) = call.get("name").and_then(|v| v.as_str()) {
                            calls.push((format!("gemini-{step}-{i}"),name.into(),call.get("args").cloned().unwrap_or_default()));
                        }
                    }
                }
                if !calls.is_empty() {
                    if let Some(content) = val.pointer("/candidates/0/content") { gemini_contents.push(content.clone()); }
                }
            }
        } else if responses {
            let mut assistant_items = Vec::new();
            if let Some(items) = val.get("output").and_then(|v| v.as_array()) {
                for item in items {
                    if item.get("type").and_then(|v| v.as_str()) == Some("function_call") {
                        if let (Some(id),Some(name)) = (item.get("call_id").and_then(|v| v.as_str()),item.get("name").and_then(|v| v.as_str())) {
                            let args = item.get("arguments").and_then(|v| v.as_str())
                                .and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
                            calls.push((id.into(),name.into(),args));
                        }
                    }
                    if let Some(parts) = item.get("content").and_then(|v| v.as_array()) {
                        for part in parts {
                            if part.get("type").and_then(|v| v.as_str()) == Some("output_text") {
                                if let Some(s) = part.get("text").and_then(|v| v.as_str()) { text.push_str(s); }
                            }
                        }
                    }
                    if matches!(item.get("type").and_then(|v| v.as_str()),Some("message" | "function_call")) {
                        assistant_items.push(item.clone());
                    }
                }
                if !calls.is_empty() { responses_input.extend(assistant_items); }
            }
        } else if let Some(message) = val.pointer("/choices/0/message") {
            if let Some(s) = message.get("content").and_then(|v| v.as_str()) { text.push_str(s); }
            if let Some(tool_calls) = message.get("tool_calls").and_then(|v| v.as_array()) {
                for call in tool_calls {
                    if let (Some(id),Some(name)) = (call.get("id").and_then(|v| v.as_str()),call.pointer("/function/name").and_then(|v| v.as_str())) {
                        let args = call.pointer("/function/arguments").and_then(|v| v.as_str())
                            .and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
                        calls.push((id.into(),name.into(),args));
                    }
                }
                if !calls.is_empty() { openai_messages.push(message.clone()); }
            }
        }
        let visible: String = text.chars().take(12_000).collect();
        for line in visible.lines() { emit(line.to_string()); }
        if text.chars().count() > 12_000 { emit("[fleet-byok] response display truncated".into()); }
        if calls.is_empty() {
            if text.trim().is_empty() { emit("[fleet-byok] provider returned no text or tool calls".into()); return -1; }
            return 0;
        }
        if calls.len() > 8 || step == 7 {
            emit("[fleet-byok] tool call limit reached".into()); return -1;
        }
        let mut anthropic_results = Vec::new();
        let mut gemini_results = Vec::new();
        for (id,name,args) in calls {
            if cancelled.load(Ordering::SeqCst) { return -1; }
            let result = execute_fleet_native_tool(&name, &args, root);
            emit(format!("[tool {}] {}", name, result.summary));
            let output: String = result.output.chars().take(4_000).collect();
            let is_error = output.starts_with("error:");
            if anthropic {
                anthropic_results.push(serde_json::json!({"type":"tool_result","tool_use_id":id,"content":output,"is_error":is_error}));
            } else if gemini {
                gemini_results.push(serde_json::json!({"functionResponse":{"name":name,"response":{"result":output,"is_error":is_error}}}));
            } else if responses {
                responses_input.push(serde_json::json!({"type":"function_call_output","call_id":id,"output":output}));
            } else {
                openai_messages.push(serde_json::json!({"role":"tool","tool_call_id":id,"content":output}));
            }
        }
        if anthropic { anthropic_messages.push(serde_json::json!({"role":"user","content":anthropic_results})); }
        if gemini { gemini_contents.push(serde_json::json!({"role":"user","parts":gemini_results})); }
    }
    -1
}

fn execute_fleet_native_tool(name: &str, args: &serde_json::Value, root: &Path) -> ByokToolResult {
    let mut attrs = HashMap::new();
    for key in ["path", "old_text", "new_text"] {
        if let Some(value) = args.get(key).and_then(|v| v.as_str()) {
            attrs.insert(key.to_string(), value.to_string());
        }
    }
    let body = args.get("content").or_else(|| args.get("query"))
        .and_then(|v| v.as_str()).unwrap_or("").to_string();
    let call = ParsedToolCall { name: name.to_string(), attrs, body };
    match name {
        "read_file" => execute_byok_read_file(&call, root),
        "list_dir" => execute_byok_list_dir(&call, root),
        "grep_search" => execute_byok_grep_search(&call, root),
        "edit_file" => execute_byok_edit_file(&call, root),
        "write_file" => execute_byok_write_file(&call, root),
        _ => ByokToolResult { tool_name: name.into(), summary: "Unsupported Fleet tool".into(),
            output: "error: unsupported Fleet tool".into(), added_todos: Vec::new() },
    }
}

impl Default for FleetWorkerRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for FleetWorkerRunner {
    fn drop(&mut self) {
        for cancelled in self.byok_cancels.values() {
            cancelled.store(true, Ordering::SeqCst);
        }
        let ids: Vec<String> = self.workers.keys().cloned().collect();
        for id in ids {
            self.kill_worker(&id);
        }
    }
}

#[cfg(test)]
mod fleet_runner_tests {
    use super::{FleetWorkerEvent, FleetWorkerRunner};

    #[test]
    fn nk03_fleet_detail() {
        let detail = super::fleet_failure_message(1, "Error: invalid transport\nfor key mcp_servers.zephyr");
        assert!(detail.contains("invalid transport"));
        assert!(detail.contains("mcp_servers.zephyr"));
        assert_eq!(super::fleet_failure_message(2, ""), "Fleet worker exited with code 2");
    }

    #[test]
    fn ignores_events_from_replaced_or_stopped_runs() {
        let mut runner = FleetWorkerRunner::new();
        runner.active_runs.insert("task".into(), "task::run-2".into());
        runner.tx.send(FleetWorkerEvent::Finished {
            task_id: "task::run-1".into(), exit_code: -1,
        }).unwrap();
        runner.tx.send(FleetWorkerEvent::OutputLine {
            task_id: "task::run-2".into(), line: "current".into(),
        }).unwrap();
        assert_eq!(runner.poll(), vec![FleetWorkerEvent::OutputLine {
            task_id: "task".into(), line: "current".into(),
        }]);
        runner.kill_worker("task");
        runner.tx.send(FleetWorkerEvent::Finished {
            task_id: "task::run-2".into(), exit_code: 0,
        }).unwrap();
        assert!(runner.poll().is_empty());
    }
}

// ============================================================================
// 4. BYOK Tool-Calling Helper
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByokToolResult {
    pub tool_name: String,
    pub summary: String,
    pub output: String,
    pub added_todos: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedToolCall {
    name: String,
    attrs: HashMap<String, String>,
    body: String,
}

fn parse_tag_attributes(raw_attrs: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    let bytes = raw_attrs.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = raw_attrs[key_start..i].trim().to_ascii_lowercase();

        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1; // skip '='

        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let value = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let val_start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let v = raw_attrs[val_start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let val_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            raw_attrs[val_start..i].to_string()
        };

        if !key.is_empty() {
            attrs.insert(key, value);
        }
    }

    attrs
}

fn parse_byok_tool_calls(reply_text: &str) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();
    let open_prefix = "<tool_call";
    let close_tag = "</tool_call>";
    let mut cursor = 0;

    while let Some(rel_start) = reply_text[cursor..].find(open_prefix) {
        let tag_start = cursor + rel_start;
        let after_prefix = tag_start + open_prefix.len();
        if let Some(next_ch) = reply_text[after_prefix..].chars().next() {
            if !next_ch.is_ascii_whitespace() && next_ch != '>' {
                cursor = after_prefix;
                continue;
            }
        }

        // Locate the closing '>' of the opening tag while respecting quotes.
        let rest = &reply_text[after_prefix..];
        let mut quote: Option<u8> = None;
        let mut open_end_rel = None;
        for (idx, b) in rest.bytes().enumerate() {
            match quote {
                Some(q) if b == q => quote = None,
                Some(_) => {}
                None if b == b'"' || b == b'\'' => quote = Some(b),
                None if b == b'>' => {
                    open_end_rel = Some(idx);
                    break;
                }
                None => {}
            }
        }

        let Some(open_end_rel) = open_end_rel else {
            break;
        };

        let attr_str = &rest[..open_end_rel];
        let body_start = after_prefix + open_end_rel + 1;
        let Some(close_rel) = reply_text[body_start..].find(close_tag) else {
            break;
        };

        let body = reply_text[body_start..body_start + close_rel].to_string();
        let attrs = parse_tag_attributes(attr_str);
        if let Some(name) = attrs.get("name").cloned() {
            calls.push(ParsedToolCall {
                name: name.trim().to_ascii_lowercase(),
                attrs,
                body,
            });
        }

        cursor = body_start + close_rel + close_tag.len();
    }

    calls
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Short-lived curl `-K` config file holding sensitive auth headers so API keys never appear
/// in OS process command-line arguments. Automatically removed on drop.
pub struct TempCurlHeaderFile {
    path: PathBuf,
}

impl TempCurlHeaderFile {
    pub fn create(headers: &[String]) -> std::io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "nakroth-curl-hdr-{}-{}-{}.cfg",
            std::process::id(),
            now_epoch_ms(),
            seq
        ));
        let mut content = String::new();
        for h in headers {
            let clean = h.replace(['\r', '\n', '"', '\\'], "");
            content.push_str("header = \"");
            content.push_str(&clean);
            content.push_str("\"\n");
        }
        std::fs::write(&path, content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempCurlHeaderFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Public wrapper enforcing strict workspace containment for BYOK structured file tools.
pub fn resolve_contained_workspace_path(
    project_root: &Path,
    raw_path: &str,
    allow_nonexistent: bool,
) -> Result<PathBuf> {
    resolve_contained_path(project_root, raw_path, allow_nonexistent)
}

/// Auto-detects a local C++ compiler: prefers `g++` first, then falls back to `clang++`
/// (including standard Windows LLVM / MinGW install paths when missing from `PATH`).
pub fn detect_cpp_compiler() -> Option<PathBuf> {
    for bin in ["g++", "clang++"] {
        if let Some(found) = resolve_cli_path_cached(bin) {
            return Some(found);
        }
    }
    #[cfg(windows)]
    {
        for candidate in [
            r"C:\msys64\ucrt64\bin\g++.exe",
            r"C:\msys64\mingw64\bin\g++.exe",
            r"C:\mingw64\bin\g++.exe",
            r"C:\Program Files\LLVM\bin\clang++.exe",
            r"C:\Program Files (x86)\LLVM\bin\clang++.exe",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Returns a deterministic `PATH` value that guarantees any detected C++ compiler directory
/// (e.g. `C:\Program Files\LLVM\bin`) is visible to BYOK shell commands.
pub fn augmented_tool_path_env() -> Option<std::ffi::OsString> {
    let compiler = detect_cpp_compiler()?;
    let bin_dir = compiler.parent()?;
    let current = std::env::var_os("PATH").unwrap_or_default();
    let already_present = std::env::split_paths(&current).any(|p| {
        #[cfg(windows)]
        {
            p.to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .eq_ignore_ascii_case(bin_dir.to_string_lossy().trim_end_matches(['\\', '/']))
        }
        #[cfg(not(windows))]
        {
            p == bin_dir
        }
    });
    if already_present {
        return None;
    }
    let mut paths = Vec::new();
    paths.push(bin_dir.to_path_buf());
    paths.extend(std::env::split_paths(&current));
    std::env::join_paths(paths).ok()
}

/// Resolves `raw_path` and guarantees it stays strictly contained inside `project_root`.
fn resolve_contained_path(
    project_root: &Path,
    raw_path: &str,
    allow_nonexistent: bool,
) -> Result<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        bail!("invalid empty or null-containing path");
    }

    let canonical_root = std::fs::canonicalize(project_root).with_context(|| {
        format!(
            "failed to canonicalize project root {}",
            project_root.display()
        )
    })?;

    let candidate_input = Path::new(trimmed);
    let combined = if candidate_input.is_absolute() {
        if let Ok(canon) = std::fs::canonicalize(candidate_input) {
            canon
        } else {
            // Re-root lexical check against canonical_root prefix if needed.
            let norm_input = normalize_lexical(candidate_input);
            let norm_root_plain = normalize_lexical(project_root);
            if let Ok(rel) = norm_input.strip_prefix(&norm_root_plain) {
                canonical_root.join(rel)
            } else {
                norm_input
            }
        }
    } else {
        canonical_root.join(candidate_input)
    };

    let normalized = normalize_lexical(&combined);
    if !normalized.starts_with(&canonical_root) {
        bail!("path escapes project root: {trimmed}");
    }

    if normalized.exists() {
        let canonical_target = std::fs::canonicalize(&normalized)
            .with_context(|| format!("failed to resolve target path {}", normalized.display()))?;
        if !canonical_target.starts_with(&canonical_root) {
            bail!("resolved path escapes project root: {trimmed}");
        }
        return Ok(canonical_target);
    }

    if !allow_nonexistent {
        bail!("file does not exist: {trimmed}");
    }

    // Walk up to the deepest existing ancestor and verify it stays inside project_root.
    let mut ancestor = normalized.as_path();
    while let Some(parent) = ancestor.parent() {
        if parent.exists() {
            let canon_parent = std::fs::canonicalize(parent)?;
            if !canon_parent.starts_with(&canonical_root) {
                bail!("parent directory escapes project root: {trimmed}");
            }
            break;
        }
        ancestor = parent;
    }

    Ok(normalized)
}

fn truncate_output(text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n... [truncated, {} total bytes]",
        &text[..end],
        text.len()
    )
}

fn execute_byok_read_file(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let raw_path = call
        .attrs
        .get("path")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(call.body.trim());

    match resolve_contained_path(project_root, raw_path, false) {
        Ok(resolved) => match std::fs::read_to_string(&resolved) {
            Ok(content) => {
                let line_count = content.lines().count();
                let output = truncate_output(content, MAX_BYOK_READ_BYTES);
                ByokToolResult {
                    tool_name: "read_file".to_string(),
                    summary: format!("Read {raw_path} ({line_count} lines)"),
                    output,
                    added_todos: Vec::new(),
                }
            }
            Err(err) => ByokToolResult {
                tool_name: "read_file".to_string(),
                summary: format!("Failed to read {raw_path}"),
                output: format!("error: {err}"),
                added_todos: Vec::new(),
            },
        },
        Err(err) => ByokToolResult {
            tool_name: "read_file".to_string(),
            summary: format!("Blocked read_file for {raw_path}"),
            output: format!("error: {err}"),
            added_todos: Vec::new(),
        },
    }
}

fn execute_byok_write_file(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let raw_path = call
        .attrs
        .get("path")
        .map(String::as_str)
        .unwrap_or("")
        .trim();

    if raw_path.is_empty() {
        return ByokToolResult {
            tool_name: "write_file".to_string(),
            summary: "Failed write_file: missing path attribute".to_string(),
            output: "error: write_file requires a path=\"...\" attribute".to_string(),
            added_todos: Vec::new(),
        };
    }

    match resolve_contained_path(project_root, raw_path, true) {
        Ok(resolved) => {
            if let Some(parent) = resolved.parent() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    return ByokToolResult {
                        tool_name: "write_file".to_string(),
                        summary: format!("Failed to create parent directory for {raw_path}"),
                        output: format!("error: {err}"),
                        added_todos: Vec::new(),
                    };
                }
            }
            let bytes_len = call.body.len();
            match std::fs::write(&resolved, &call.body) {
                Ok(()) => ByokToolResult {
                    tool_name: "write_file".to_string(),
                    summary: format!("Wrote {raw_path} ({bytes_len} bytes)"),
                    output: format!("ok: wrote {bytes_len} bytes to {raw_path}"),
                    added_todos: Vec::new(),
                },
                Err(err) => ByokToolResult {
                    tool_name: "write_file".to_string(),
                    summary: format!("Failed to write {raw_path}"),
                    output: format!("error: {err}"),
                    added_todos: Vec::new(),
                },
            }
        }
        Err(err) => ByokToolResult {
            tool_name: "write_file".to_string(),
            summary: format!("Blocked write_file for {raw_path}"),
            output: format!("error: {err}"),
            added_todos: Vec::new(),
        },
    }
}

fn execute_byok_edit_file(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let raw_path = call
        .attrs
        .get("path")
        .map(String::as_str)
        .unwrap_or("")
        .trim();
    let old_text = call
        .attrs
        .get("old_text")
        .or_else(|| call.attrs.get("old_string"))
        .map(String::as_str)
        .unwrap_or("");
    let new_text = call
        .attrs
        .get("new_text")
        .or_else(|| call.attrs.get("new_string"))
        .map(String::as_str)
        .unwrap_or(call.body.as_str());
    if raw_path.is_empty() || old_text.is_empty() {
        return ByokToolResult {
            tool_name: "edit_file".to_string(),
            summary: "Failed edit_file: missing path/old_text".to_string(),
            output: "error: edit_file requires path=\"...\" and old_text=\"...\"".to_string(),
            added_todos: Vec::new(),
        };
    }
    match resolve_contained_path(project_root, raw_path, false) {
        Ok(resolved) => match std::fs::read_to_string(&resolved) {
            Ok(current) if current.contains(old_text) => {
                let updated = current.replacen(old_text, new_text, 1);
                match std::fs::write(&resolved, &updated) {
                    Ok(()) => {
                        let mut diff = String::new();
                        for l in old_text.lines().take(20) {
                            diff.push_str(&format!("- {l}\n"));
                        }
                        for l in new_text.lines().take(20) {
                            diff.push_str(&format!("+ {l}\n"));
                        }
                        ByokToolResult {
                            tool_name: "edit_file".to_string(),
                            summary: format!("Edited {raw_path}"),
                            output: diff,
                            added_todos: Vec::new(),
                        }
                    }
                    Err(err) => ByokToolResult {
                        tool_name: "edit_file".to_string(),
                        summary: format!("Failed to write {raw_path}"),
                        output: format!("error: {err}"),
                        added_todos: Vec::new(),
                    },
                }
            }
            Ok(_) => ByokToolResult {
                tool_name: "edit_file".to_string(),
                summary: format!("old_text not found in {raw_path}"),
                output: "error: old_text did not match file contents".to_string(),
                added_todos: Vec::new(),
            },
            Err(err) => ByokToolResult {
                tool_name: "edit_file".to_string(),
                summary: format!("Failed to read {raw_path}"),
                output: format!("error: {err}"),
                added_todos: Vec::new(),
            },
        },
        Err(err) => ByokToolResult {
            tool_name: "edit_file".to_string(),
            summary: format!("Blocked edit_file for {raw_path}"),
            output: format!("error: {err}"),
            added_todos: Vec::new(),
        },
    }
}

fn execute_byok_list_dir(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let raw_path = call
        .attrs
        .get("path")
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(".");
    match resolve_contained_path(project_root, raw_path, false) {
        Ok(resolved) => match std::fs::read_dir(&resolved) {
            Ok(rd) => {
                let mut entries: Vec<String> = rd
                    .flatten()
                    .map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if e.path().is_dir() {
                            format!("{name}/")
                        } else {
                            name
                        }
                    })
                    .collect();
                entries.sort();
                let total = entries.len();
                let out: Vec<String> = entries.into_iter().take(500).collect();
                ByokToolResult {
                    tool_name: "list_dir".to_string(),
                    summary: format!("Listed {raw_path} ({total} entries)"),
                    output: out.join("\n"),
                    added_todos: Vec::new(),
                }
            }
            Err(err) => ByokToolResult {
                tool_name: "list_dir".to_string(),
                summary: format!("Failed to list {raw_path}"),
                output: format!("error: {err}"),
                added_todos: Vec::new(),
            },
        },
        Err(err) => ByokToolResult {
            tool_name: "list_dir".to_string(),
            summary: format!("Blocked list_dir for {raw_path}"),
            output: format!("error: {err}"),
            added_todos: Vec::new(),
        },
    }
}

fn execute_byok_grep_search(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let query = call
        .attrs
        .get("query")
        .or_else(|| call.attrs.get("pattern"))
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(call.body.trim())
        .to_string();
    if query.is_empty() {
        return ByokToolResult {
            tool_name: "grep_search".to_string(),
            summary: "grep_search needs a query".to_string(),
            output: "error: empty query".to_string(),
            added_todos: Vec::new(),
        };
    }
    let needle = query.to_lowercase();
    let skip = [".git", "target", "node_modules", "dist", "build", ".next"];
    let mut stack = vec![project_root.to_path_buf()];
    let mut files = 0usize;
    let mut matches: Vec<String> = Vec::new();
    while let Some(dir) = stack.pop() {
        if files >= 2000 || matches.len() >= 200 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if skip.contains(&name.as_str()) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > 1_048_576 {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            files += 1;
            let rel = path.strip_prefix(project_root).unwrap_or(&path);
            for (i, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    matches.push(format!("{}:{}: {}", rel.display(), i + 1, line.trim()));
                    if matches.len() >= 200 {
                        break;
                    }
                }
            }
        }
    }
    let summary = format!("{} matches for `{query}`", matches.len());
    ByokToolResult {
        tool_name: "grep_search".to_string(),
        summary,
        output: matches.join("\n"),
        added_todos: Vec::new(),
    }
}

fn execute_byok_run_cmd(call: &ParsedToolCall, project_root: &Path) -> ByokToolResult {
    let command_text = call.body.trim();
    if command_text.is_empty() {
        return ByokToolResult {
            tool_name: "run_cmd".to_string(),
            summary: "Skipped empty run_cmd".to_string(),
            output: "error: empty command".to_string(),
            added_todos: Vec::new(),
        };
    }

    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd.exe");
        c.args(["/C", command_text]);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command_text]);
        c
    };

    if project_root.is_dir() {
        cmd.current_dir(project_root);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return ByokToolResult {
                tool_name: "run_cmd".to_string(),
                summary: format!("Failed to execute `{command_text}`"),
                output: format!("error: {err}"),
                added_todos: Vec::new(),
            };
        }
    };
    let _tree_guard = ProcessTreeGuard::attach(&child);
    let out_h = child.stdout.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut s, &mut buf);
            buf
        })
    });
    let err_h = child.stderr.take().map(|mut s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(&mut s, &mut buf);
            buf
        })
    });

    const BYOK_CMD_TIMEOUT: Duration = Duration::from_secs(60);
    let started = std::time::Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if started.elapsed() >= BYOK_CMD_TIMEOUT {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break None,
        }
    };
    let stdout_bytes = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr_bytes = err_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    let mut combined = String::new();
    if !stdout.is_empty() {
        combined.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    if timed_out {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str("[timed out after 60s and terminated]");
    }
    let code = status.and_then(|s| s.code()).unwrap_or(-1);
    let preview: String = command_text.chars().take(60).collect();
    ByokToolResult {
        tool_name: "run_cmd".to_string(),
        summary: if timed_out {
            format!("Timed out `{preview}` (60s)")
        } else {
            format!("Ran `{preview}` (exit {code})")
        },
        output: truncate_output(combined, MAX_BYOK_CMD_OUTPUT_BYTES),
        added_todos: Vec::new(),
    }
}

fn execute_byok_todo_add(call: &ParsedToolCall) -> ByokToolResult {
    let todos: Vec<String> = call
        .body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();

    let count = todos.len();
    let summary = if count == 1 {
        format!("Added todo: {}", todos[0])
    } else {
        format!("Added {count} todos")
    };
    let output = todos.join("\n");

    ByokToolResult {
        tool_name: "todo_add".to_string(),
        summary,
        output,
        added_todos: todos,
    }
}

fn execute_byok_computer_use(call: &ParsedToolCall) -> ByokToolResult {
    let capture_dir = paths::app_data_dir().join("captures");
    let res = computer_use::dispatch_tool_call(&call.name, call.body.trim(), &capture_dir);
    match res {
        Ok(out) => ByokToolResult {
            tool_name: call.name.clone(),
            summary: out.lines().next().unwrap_or("OK").chars().take(90).collect(),
            output: out,
            added_todos: Vec::new(),
        },
        Err(e) => {
            let msg = e.to_string();
            let prefix = if msg.starts_with("Blocked:") {
                "Blocked"
            } else {
                "Error"
            };
            ByokToolResult {
                tool_name: call.name.clone(),
                summary: format!("{prefix}: {} — {}", call.name, msg.chars().take(70).collect::<String>()),
                output: msg,
                added_todos: Vec::new(),
            }
        }
    }
}

/// Chat permits computer use and shared todos, but no file or shell tools.
pub fn chat_tool_result_allowed(tool: &str) -> bool {
    tool.starts_with("computer_") || matches!(tool, "todo_add" | "todo_write" | "todowrite" | "update_steps")
}

/// Parses `<tool_call ...>...</tool_call>` directives from a BYOK model reply and executes them
/// safely within `project_root`. Chat restrictions apply before any tool executes.
pub fn parse_and_execute_byok_tool_calls(
    reply_text: &str,
    project_root: &Path,
    in_chat: bool,
) -> Vec<ByokToolResult> {
    let calls = parse_byok_tool_calls(reply_text);
    let mut results = Vec::with_capacity(calls.len());

    for call in calls {
        if in_chat && !chat_tool_result_allowed(&call.name) {
            continue;
        }
        let tool = match call.name.as_str() {
            "read" | "view_file" => "read_file",
            "write" | "create_file" => "write_file",
            "edit" | "multiedit" | "str_replace" | "apply_patch" | "replace" => "edit_file",
            "grep" | "search" | "rg" => "grep_search",
            "list" | "ls" | "list_directory" | "list_files" => "list_dir",
            "shell" | "bash" | "execute" | "terminal" | "run_command" => "run_cmd",
            other => other,
        };
        let res = match tool {
            "read_file" => execute_byok_read_file(&call, project_root),
            "write_file" => execute_byok_write_file(&call, project_root),
            "edit_file" => execute_byok_edit_file(&call, project_root),
            "grep_search" => execute_byok_grep_search(&call, project_root),
            "list_dir" => execute_byok_list_dir(&call, project_root),
            "run_cmd" => execute_byok_run_cmd(&call, project_root),
            "todo_add" | "todo_write" | "todowrite" | "update_steps" => execute_byok_todo_add(&call),
            "computer_screenshot"
            | "computer_window_screenshot"
            | "computer_launch"
            | "computer_windows"
            | "computer_focus"
            | "computer_manage_window"
            | "computer_click"
            | "computer_drag"
            | "computer_type"
            | "computer_key"
            | "computer_scroll"
            | "computer_clipboard_read"
            | "computer_clipboard_write"
            | "computer_screen_info"
            | "computer_processes"
            | "computer_wait" => execute_byok_computer_use(&call),
            other => ByokToolResult {
                tool_name: other.to_string(),
                summary: format!("Unsupported tool call: {other}"),
                output: format!("error: unknown BYOK tool `{other}`"),
                added_todos: Vec::new(),
            },
        };
        results.push(res);
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_project_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-persistent-agent-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn chat_mode_keeps_todo_results_but_blocks_file_tools() {
        assert!(chat_tool_result_allowed("todo_add"));
        assert!(chat_tool_result_allowed("computer_screenshot"));
        assert!(!chat_tool_result_allowed("write_file"));

        let root = make_temp_project_dir("chat-todo");
        let reply = r#"<tool_call name="write_file" path="should-not-exist.txt">blocked</tool_call>
<tool_call name="todo_add">Plan today's work</tool_call>"#;
        let results = parse_and_execute_byok_tool_calls(reply, &root, true);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].added_todos, vec!["Plan today's work"]);
        assert!(!root.join("should-not-exist.txt").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nk21_orphaned_pipe_only_times_out_after_process_exit() {
        let mut worker = PersistentProtocolWorker::new(PersistentCliProtocol::CodexAppServer,
            PathBuf::from("unused-fixture"), String::new(), None, None);
        worker.alive.store(true, Ordering::SeqCst);
        assert!(worker.poll_events().is_empty());
        worker.exec_exited_at=Some(std::time::Instant::now()-Duration::from_secs(6));
        let events=worker.poll_events();
        assert!(matches!(events.last(), Some(Ok(AcpStreamEvent::TurnCompleted { stop_reason, .. })) if stop_reason=="error"));
        assert!(!worker.is_alive());
        assert!(worker.poll_events().is_empty());
    }

    #[test]
    fn nk21_terminal_output_is_distinct_from_exit_success() {
        let mut turn = CliTurn::default();
        assert!(!turn.output_finished());
        turn.should_forward(&AcpStreamEvent::MessageDelta { message_id: "m".into(), text_delta: "answer".into() });
        assert!(!turn.output_finished());
        turn.should_forward(&AcpStreamEvent::TurnCompleted { stop_reason: "end_turn".into(), total_duration_ms: 1 });
        assert!(turn.output_finished());
        let (detail, end) = turn.finish(2, "SessionEnd hook failed");
        assert_eq!(detail.as_deref(), Some("SessionEnd hook failed"));
        assert!(matches!(end, AcpStreamEvent::TurnCompleted { stop_reason, .. } if stop_reason == "error"));
    }

    #[test]
    fn nk04_fatal_transport() {
        let stderr = "Error loading config: invalid transport\nfor key mcp_servers.zephyr";
        let turn = CliTurn { has_output: true, ..Default::default() };
        let (detail, end) = turn.finish(0, stderr);
        assert_eq!(detail.as_deref(), Some(stderr));
        assert!(matches!(end, AcpStreamEvent::TurnCompleted { stop_reason, .. } if stop_reason == "error"));
        assert!(!fatal_config_line("warning: invalid transport for optional server"));
    }

    #[test]
    fn nk03_exit_status() {
        let mut turn = CliTurn::default();
        assert!(turn.should_forward(&AcpStreamEvent::MessageDelta {
            message_id: "partial".into(), text_delta: "working".into(),
        }));
        assert!(!turn.should_forward(&AcpStreamEvent::TurnCompleted {
            stop_reason: "end_turn".into(), total_duration_ms: 42,
        }));
        let (detail, end) = turn.finish(1, "invalid transport\nfor key mcp_servers.zephyr");
        assert!(detail.unwrap().contains("mcp_servers.zephyr"));
        assert!(matches!(end, AcpStreamEvent::TurnCompleted { stop_reason, total_duration_ms: 42 } if stop_reason == "error"));
        assert!(CliTurn::default().finish(0, "").0.is_some());
        let mut turn = CliTurn::default();
        turn.should_forward(&AcpStreamEvent::Error { code: "agent".into(), message: "failed".into() });
        assert!(matches!(turn.finish(0, "").1, AcpStreamEvent::TurnCompleted { stop_reason, .. } if stop_reason == "error"));
        let mut turn = CliTurn::default();
        turn.should_forward(&AcpStreamEvent::MessageDelta { message_id: "ok".into(), text_delta: "done".into() });
        assert!(matches!(turn.finish(0, "diagnostic"), (None, AcpStreamEvent::TurnCompleted { stop_reason, .. }) if stop_reason == "end_turn"));
    }

    #[test]
    fn formats_valid_ndjson_user_message_line() {
        let line = format_stream_json_user_message("Hello \"world\"\nLine 2");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);

        let val: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(val["type"], "user");
        assert_eq!(val["message"]["role"], "user");
        assert_eq!(val["message"]["content"][0]["type"], "text");
        assert_eq!(
            val["message"]["content"][0]["text"],
            "Hello \"world\"\nLine 2"
        );
    }

    #[test]
    fn enforces_effort_and_thinking_hygiene() {
        assert_eq!(resolve_effort_and_thinking_env(""), (None, None));
        assert_eq!(resolve_effort_and_thinking_env("default"), (None, None));
        assert_eq!(
            resolve_effort_and_thinking_env("low"),
            (Some("low".to_string()), None)
        );
        assert_eq!(
            resolve_effort_and_thinking_env("medium"),
            (Some("medium".to_string()), None)
        );
        assert_eq!(
            resolve_effort_and_thinking_env("high"),
            (Some("high".to_string()), Some("16000"))
        );
        assert_eq!(
            resolve_effort_and_thinking_env("xhigh"),
            (Some("xhigh".to_string()), Some("31999"))
        );
        assert_eq!(
            resolve_effort_and_thinking_env("MAX"),
            (Some("max".to_string()), Some("31999"))
        );
    }

    #[test]
    fn parses_and_executes_byok_tool_calls_with_path_containment() {
        let root = make_temp_project_dir("byok");

        let reply = r#"
Let me create a file, read it, run a command, and log a todo:
<tool_call name="write_file" path="notes/hello.txt">Hello Nakroth</tool_call>
<tool_call name="read_file">notes/hello.txt</tool_call>
<tool_call name="write_file" path="../escape.txt">nope</tool_call>
<tool_call name="read_file">../../etc/passwd</tool_call>
<tool_call name="run_cmd">echo BYOK_CMD_OK</tool_call>
<tool_call name="todo_add">Wire persistent worker
Add PTY resize test</tool_call>
"#;

        let results = parse_and_execute_byok_tool_calls(reply, &root, false);
        assert_eq!(results.len(), 6);

        assert_eq!(results[0].tool_name, "write_file");
        assert!(results[0].summary.contains("Wrote notes/hello.txt"));

        assert_eq!(results[1].tool_name, "read_file");
        assert_eq!(results[1].output, "Hello Nakroth");

        assert_eq!(results[2].tool_name, "write_file");
        assert!(results[2].summary.contains("Blocked"));
        assert!(!root.parent().unwrap().join("escape.txt").exists());

        assert_eq!(results[3].tool_name, "read_file");
        assert!(results[3].summary.contains("Blocked"));

        assert_eq!(results[4].tool_name, "run_cmd");
        assert!(results[4].output.contains("BYOK_CMD_OK"));

        assert_eq!(results[5].tool_name, "todo_add");
        assert_eq!(
            results[5].added_todos,
            vec!["Wire persistent worker", "Add PTY resize test"]
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cli_path_cache_returns_consistent_result_and_clears() {
        clear_cli_path_cache();
        let nonexistent = "__nakroth_definitely_missing_binary_xyz__";
        assert_eq!(resolve_cli_path_cached(nonexistent), None);
        // Second lookup hits cache cleanly.
        assert_eq!(resolve_cli_path_cached(nonexistent), None);
        clear_cli_path_cache();
        assert_eq!(resolve_cli_path_cached(""), None);
    }

    #[test]
    fn formats_valid_agy_ndjson_and_normalizes_agy_models() {
        let line = format_agy_stream_json_user_message("check latency");
        assert!(line.ends_with('\n'));
        let val: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(val["event"], "user");
        assert_eq!(val["message"]["role"], "user");
        assert_eq!(val["message"]["content"][0]["text"], "check latency");

        assert_eq!(
            normalize_agy_model_id("agy-cli/gemini-4-neon[1m]", "low"),
            Some("gemini-4-neon-low".to_string())
        );
        assert_eq!(
            normalize_agy_model_id("gemini-3.8-flash-low", "high"),
            Some("gemini-3.8-flash-low".to_string())
        );
        assert_eq!(normalize_agy_model_id("Default (recommended)", "low"), None);
    }

    #[test]
    #[cfg(windows)]
    fn windows_codex_npm_keeps_stdin_and_config_arguments_literal() {
        let root = std::env::temp_dir().join(format!("nk codex {}", uuid::Uuid::new_v4()));
        let entry = root.join("node_modules/@openai/codex/bin/codex.js");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        std::fs::write(&entry, r#"const fs=require('fs'); console.log(JSON.stringify([process.argv.slice(2),fs.readFileSync(0,'utf8')]))"#).unwrap();
        let args = ["exec", "--json", "-c", "model_reasoning_effort=\"low\"", "-c", "mcp_servers.test.enabled=false", "-"];
        for ext in ["ps1", "cmd"] {
            let shim = root.join(format!("codex.{ext}"));
            std::fs::write(&shim, "").unwrap();
            let mut cmd = build_cli_command(&shim);
            assert_eq!(cmd.get_args().next(), Some(entry.as_os_str()));
            let mut child = cmd.args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
            let prompt = "halo ?\n& | $env:TEST \"quoted\"";
            std::io::Write::write_all(&mut child.stdin.take().unwrap(), prompt.as_bytes()).unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            assert_eq!(serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(), serde_json::json!([args, prompt]));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parses_stdio_permission_requests_and_builds_multi_cli_protocol_args() {
        let claude_req = r#"{"type":"control_request","request_id":"req-9","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"cargo test"}}}"#;
        let p = parse_stdio_permission_request(claude_req).unwrap();
        assert_eq!(p.request_id, "req-9");
        assert_eq!(p.tool_name, "Bash");
        assert_eq!(p.protocol, PermissionProtocol::ClaudeControl);
        let resp = format_claude_permission_response("req-9", true);
        assert!(resp.contains(r#""behavior":"allow""#));

        let acp_req = r#"{"jsonrpc":"2.0","id":42,"method":"session/request_permission","params":{"toolCall":{"title":"Write File","rawInput":{"path":"a.rs"}}}}"#;
        let p2 = parse_stdio_permission_request(acp_req).unwrap();
        assert_eq!(p2.request_id, "42");
        assert_eq!(p2.protocol, PermissionProtocol::AcpJsonRpc);
        let resp2 = format_acp_permission_response("42", false);
        assert!(resp2.contains(r#""optionId":"reject_once""#));

        let extended_astra = acp_client::sync::codex_extended_window_for_model("gpt-6.2-astra")
            .map(|window| vec!["-c".to_string(), format!("model_context_window={window}")])
            .unwrap_or_default();
        let mut expected_resume = vec!["exec", "--json", "resume", "s1", "-m", "gpt-6.2-astra"]
            .into_iter().map(str::to_string).collect::<Vec<_>>();
        expected_resume.extend(extended_astra.clone());
        expected_resume.push("hi".into());
        assert_eq!(
            PersistentCliProtocol::CodexAppServer.build_turn_args("hi", Some("gpt-6.2-astra (codex config)"), Some("s1")),
            expected_resume
        );
        let mut expected_new = vec!["exec", "--json", "-m", "gpt-6.2-astra"]
            .into_iter().map(str::to_string).collect::<Vec<_>>();
        expected_new.extend(extended_astra);
        expected_new.push("hi".into());
        assert_eq!(
            PersistentCliProtocol::CodexAppServer.build_turn_args("hi", Some("gpt-6.2-astra"), None),
            expected_new
        );
        for model in ["gpt-6-astra", "gpt-6.1-astra"] {
            let mut expected = vec!["exec", "--json", "-m", model]
                .into_iter().map(str::to_string).collect::<Vec<_>>();
            if let Some(window) = acp_client::sync::codex_extended_window_for_model(model) {
                expected.extend(["-c".to_string(), format!("model_context_window={window}")]);
            }
            expected.push("hi".into());
            assert_eq!(
                PersistentCliProtocol::CodexAppServer.build_turn_args("hi", Some(model), None),
                expected
            );
        }
        assert_eq!(
            sanitize_cli_model_arg(Some("gpt-6.2-astra (codex config)")),
            Some("gpt-6.2-astra".into())
        );
        assert_eq!(
            PersistentCliProtocol::OpenCodeSession.build_turn_args("hi", Some("claude"), Some("oc1")),
            vec!["run", "--format", "json", "--thinking", "--session", "oc1", "--model", "claude", "hi"]
        );
        assert_eq!(
            PersistentCliProtocol::OmpPiRpc.build_turn_args("hi", Some("agentrouter/gpt-6.1-sol:low (role:default)"), None),
            vec!["--mode", "json", "-p", "--model", "agentrouter/gpt-6.1-sol:low", "hi"]
        );
        assert_eq!(
            PersistentCliProtocol::OmpPiRpc.build_turn_args("hi", None, Some("omp-s1")),
            vec!["--mode", "json", "-p", "--resume", "omp-s1", "hi"]
        );
        assert!(agy_model_has_effort_tier("gemini-4-neon-low"));
        assert!(agy_model_has_effort_tier("claude-opus-5-5-high"));
        assert!(!agy_model_has_effort_tier("gemini-pro-orchestrator"));
        assert!(is_benign_cli_stderr("[claude-code:unrecognized_model] {\"model\":\"x\"}"));
        assert!(is_benign_cli_stderr("warning: ignoring unsupported stream input"));
        assert!(!is_benign_cli_stderr("error: invalid model selection"));
        assert!(is_stale_session_error("Error: Session \"08512f9b-b4a4-421f-8bbd-5673ecde8cfe\" not found."));
        assert!(is_stale_session_error("No conversation found with ID xyz"));
        assert!(!is_stale_session_error("rate limit exceeded"));
        let rpc_prompt = PersistentProtocolWorker::format_omp_rpc_prompt("halo");
        assert!(rpc_prompt.contains(r#""type":"prompt""#) && rpc_prompt.contains(r#""message":"halo""#));
    }

    #[test]
    fn think_tag_stream_parser_handles_split_chunks_and_thought_tags() {
        let mut p = ThinkTagStreamParser::new();
        let (t1, v1) = p.push("Pre <thi");
        assert_eq!(t1, "");
        assert_eq!(v1, "Pre ");
        let (t2, v2) = p.push("nk>step 1 ");
        assert_eq!(t2, "step 1 ");
        assert_eq!(v2, "");
        let (t3, v3) = p.push("step 2</th");
        assert_eq!(t3, "step 2");
        assert_eq!(v3, "");
        let (t4, v4) = p.push("ink>Final answer!");
        assert_eq!(t4, "");
        assert_eq!(v4, "Final answer!");
        let (t5, v5) = p.finish();
        assert_eq!(t5, "");
        assert_eq!(v5, "");
    }

    #[test]
    fn kybern_helpers_filter_bun_noise_normalize_omp_profile_and_format_acp() {
        assert_eq!(normalize_omp_profile(Some("default")), None);
        assert_eq!(normalize_omp_profile(Some("  ")), None);
        assert_eq!(normalize_omp_profile(Some("../bad")), None);
        assert_eq!(normalize_omp_profile(Some("work-fast")), Some("work-fast".into()));

        assert!(is_bun_stacktrace_noise("113321 |   ue = await Bun.file(ce).json();"));
        assert!(is_bun_stacktrace_noise("at async loadPlugins (B:/~BUN/root/omp.exe:113321:5)"));
        assert!(is_bun_stacktrace_noise("errno: -4094"));
        assert!(!is_bun_stacktrace_noise("Authentication failed: invalid token"));

        assert!(is_sqlite_locked_error("Error: database is locked (SQLITE_BUSY)"));
        assert!(!is_sqlite_locked_error("connection refused"));

        let acp_prompt = format_agy_acp_prompt_request(10, "sid-1", "hi");
        assert!(acp_prompt.contains(r#""method":"session/prompt""#) && acp_prompt.contains(r#""sessionId":"sid-1""#));
        let acp_cancel = format_agy_acp_cancel_notification("sid-1");
        assert!(acp_cancel.contains(r#""method":"session/cancel""#));
        let acp_model = format_agy_acp_set_model_request(11, "sid-1", "gemini-4-neon-low");
        assert!(acp_model.contains(r#""method":"session/set_model""#));

        let omp_m = PersistentProtocolWorker::format_omp_rpc_set_model("o2p/hy4-flash-free").unwrap();
        assert!(omp_m.contains(r#""provider":"o2p""#) && omp_m.contains(r#""modelId":"hy4-flash-free""#));
        let pi_nested_m = PersistentProtocolWorker::format_omp_rpc_set_model("magpie/codex/gpt-6.2-sol").unwrap();
        assert!(pi_nested_m.contains(r#""provider":"magpie""#) && pi_nested_m.contains(r#""modelId":"codex/gpt-6.2-sol""#));
        let oc_cfg = PersistentProtocolWorker::format_acp_set_config_option(12, "ses_1", "model", "magpie/codex/gpt-6-astra");
        assert!(oc_cfg.contains(r#""method":"session/set_config_option""#) && oc_cfg.contains(r#""configId":"model""#) && oc_cfg.contains(r#""value":"magpie/codex/gpt-6-astra""#));
        let omp_t = PersistentProtocolWorker::format_omp_rpc_set_thinking_level("high").unwrap();
        assert!(omp_t.contains(r#""type":"set_thinking_level""#) && omp_t.contains(r#""level":"high""#));

        // Codex CLI stderr / tracing noise must NEVER leak into chat transcript
        assert!(is_benign_cli_stderr("Reading additional input from stdin..."));
        assert!(is_benign_cli_stderr(
            "2026-11-27T04:03:16.339863Z ERROR codex_core::session::session: failed to load skill C:\\Users\\Zyrex\\.codex\\skills\\azure-app-onboard\\deploy\\SKILL.md: missing YAML frontmatter"
        ));
        assert!(is_benign_cli_stderr(
            "2026-11-27T04:03:18.846306Z ERROR rmcp::transport::worker: worker quit with fatal: Transport channel closed"
        ));
        assert!(!is_benign_cli_stderr("Error: 401 Unauthorized — invalid OpenAI API key"));
    }
}
