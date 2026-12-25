//! Live LSP Client, Real DAP Debugger Session, Shadow Checkpoint/Rewind, and Real MCP Stdio Runtime.

use crate::{NakrothRootWindow, OpenDocumentKind};
use lang::lsp::{default_server_spec, discover_server_binary, LspStdioClient};
use lang::LanguageId;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use storage::checkpoint::RewindMode;

pub(super) fn path_to_file_uri(p: &Path) -> String {
    let raw = p.to_string_lossy().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}

fn lang_id_str(lang: LanguageId) -> &'static str {
    match lang {
        LanguageId::Rust => "rust",
        LanguageId::TypeScript => "typescript",
        LanguageId::Tsx => "typescriptreact",
        LanguageId::JavaScript => "javascript",
        LanguageId::Jsx => "javascriptreact",
        LanguageId::Python => "python",
        LanguageId::Go => "go",
        LanguageId::C => "c",
        LanguageId::Cpp => "cpp",
        LanguageId::Zig => "zig",
        LanguageId::Lua => "lua",
        LanguageId::Json => "json",
        LanguageId::Toml => "toml",
        LanguageId::Yaml => "yaml",
        LanguageId::Html => "html",
        LanguageId::Css => "css",
        LanguageId::Markdown => "markdown",
        _ => "plaintext",
    }
}

pub(super) struct PendingDebug {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub args: Vec<String>,
    pub launch: Value,
}

impl PendingDebug {
    pub fn can_start(&self, project: &Path, code: i32) -> bool {
        code == 0 && self.root == project
    }
}

fn prepare_task_command(task: vsix_ext::launch::BeforeLaunch) -> std::process::Command {
    let mut command = if task.shell {
        let mut script = task.command;
        for arg in task.args {
            script.push_str(" '");
            #[cfg(windows)]
            script.push_str(&arg.replace('\'', "''"));
            #[cfg(not(windows))]
            script.push_str(&arg.replace('\'', "'\\''"));
            script.push('\'');
        }
        #[cfg(windows)]
        script.push_str("\nif (-not $?) { exit 1 }");
        crate::hidden_shell_command(&script)
    } else {
        let mut command = crate::hidden_command(&task.command);
        command.args(task.args);
        command
    };
    command.current_dir(task.cwd).envs(task.env);
    command
}

/// Discovers a real installed DAP adapter binary on PATH or standard install dirs.
fn discover_dap_adapter(lang: LanguageId) -> Option<(PathBuf, Vec<&'static str>)> {
    let candidates: &[(&str, &[&str])] = match lang {
        LanguageId::Python => &[("debugpy-adapter", &[]), ("python", &["-m", "debugpy.adapter"])],
        LanguageId::Go => &[("dlv", &["dap"])],
        _ => &[("codelldb", &[]), ("lldb-dap", &[]), ("lldb-vscode", &[])],
    };
    for (bin, args) in candidates {
        if let Some(found) = crate::persistent_agent::resolve_cli_path_cached(bin) {
            return Some((found, args.to_vec()));
        }
    }
    None
}

/// Discovered tool from a live MCP stdio server.
#[derive(Debug, Clone)]
pub struct LiveMcpToolSpec {
    pub server_name: String,
    pub command: String,
    pub args: Vec<String>,
    pub tool_name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Performs a bounded one-shot JSON-RPC 2.0 `initialize` + `tools/list` against an enabled
/// stdio MCP server (`<= 4s` timeout) to discover its real tools.
pub fn probe_mcp_server_tools(
    server_name: &str,
    command: &str,
    args: &[String],
    cwd: &Path,
) -> Vec<LiveMcpToolSpec> {
    let Some(bin) = crate::persistent_agent::resolve_cli_path_cached(command) else {
        return Vec::new();
    };
    let mut cmd = crate::persistent_agent::build_cli_command(&bin);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return Vec::new();
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return Vec::new();
    };

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "Nakroth", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let init_notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
    let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    let _ = writeln!(stdin, "{init_req}");
    let _ = writeln!(stdin, "{init_notif}");
    let _ = writeln!(stdin, "{list_req}");
    let _ = stdin.flush();
    drop(stdin);

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        let mut found = Vec::new();
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id").and_then(|v| v.as_u64()) == Some(2) {
                    if let Some(arr) = val.pointer("/result/tools").and_then(|v| v.as_array()) {
                        found = arr.clone();
                    }
                    break;
                }
            }
        }
        let _ = tx.send(found);
    });

    let tools_raw = rx
        .recv_timeout(std::time::Duration::from_millis(3500))
        .unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();

    tools_raw
        .into_iter()
        .filter_map(|t| {
            let name = t.get("name")?.as_str()?.to_string();
            let desc = t
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("MCP tool")
                .to_string();
            let schema = t
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
            Some(LiveMcpToolSpec {
                server_name: server_name.to_string(),
                command: command.to_string(),
                args: args.to_vec(),
                tool_name: name,
                description: desc,
                input_schema: schema,
            })
        })
        .collect()
}

/// Invokes a real tool on a stdio MCP server via JSON-RPC 2.0 `tools/call`.
pub fn call_mcp_stdio_tool(
    command: &str,
    args: &[String],
    tool_name: &str,
    tool_args: &Value,
    cwd: &Path,
) -> Result<String, String> {
    let bin = crate::persistent_agent::resolve_cli_path_cached(command)
        .ok_or_else(|| format!("MCP binary `{command}` not found on PATH"))?;
    let mut cmd = crate::persistent_agent::build_cli_command(&bin);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn MCP server `{command}`: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "MCP stdin unavailable".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "MCP stdout unavailable".to_string())?;

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "Nakroth", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let init_notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": tool_name, "arguments": tool_args }
    });
    let _ = writeln!(stdin, "{init_req}");
    let _ = writeln!(stdin, "{init_notif}");
    let _ = writeln!(stdin, "{call_req}");
    let _ = stdin.flush();
    drop(stdin);

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id").and_then(|v| v.as_u64()) == Some(2) {
                    let _ = tx.send(val);
                    return;
                }
            }
        }
    });

    let resp = rx
        .recv_timeout(std::time::Duration::from_secs(12))
        .map_err(|_| format!("MCP tool `{tool_name}` timed out after 12s"));
    let _ = child.kill();
    let _ = child.wait();

    let val = resp?;
    if let Some(err) = val.get("error") {
        return Err(format!("MCP error: {err}"));
    }
    if let Some(content) = val.pointer("/result/content").and_then(|v| v.as_array()) {
        let parts: Vec<String> = content
            .iter()
            .filter_map(|c| c.get("text").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        if !parts.is_empty() {
            return Ok(parts.join("\n"));
        }
    }
    Ok(val.get("result").map(|v| v.to_string()).unwrap_or_else(|| "OK".into()))
}

impl NakrothRootWindow {
    /// Auto-starts a real stdio Language Server (`rust-analyzer`, `typescript-language-server`,
    /// `pyright-langserver`, `gopls`, `clangd`, etc.) for `path` if installed & enabled in Settings.
    pub fn ensure_lsp_started_for_path(&mut self, path: &Path) {
        let lang = LanguageId::from_path(path);
        let Some(spec) = default_server_spec(lang) else {
            return;
        };
        if self
            .settings
            .disabled_lsp_servers
            .iter()
            .any(|d| d.eq_ignore_ascii_case(spec.binary_name))
        {
            return;
        }
        if self.lsp_client.is_none() {
            let root = PathBuf::from(&self.project_path);
            if let Some(bin) = discover_server_binary(spec.binary_name, Some(&root)) {
                let root_uri = path_to_file_uri(&root);
                match LspStdioClient::start(&bin, spec.args, &root_uri) {
                    Ok(client) => {
                        self.lsp_client = Some(client);
                        self.output_channels.push(
                            "LSP",
                            format!("Started live LSP server `{}` for {}", spec.binary_name, root.display()),
                        );
                    }
                    Err(e) => {
                        self.output_channels.push("LSP", format!("LSP start skipped: {e}"));
                    }
                }
            }
        }
        if let Some(lsp) = self.lsp_client.as_mut() {
            if let Ok(text) = std::fs::read_to_string(path) {
                let uri = path_to_file_uri(path);
                let _ = lsp.did_open(&uri, lang_id_str(lang), &text);
            }
        }
    }

    /// Sends real `textDocument/didChange` to the live LSP server after an editor edit.
    pub fn notify_lsp_active_tab_changed(&mut self) {
        if self.lsp_client.is_none() { return; }
        let Some(idx) = self.active_tab_idx else { return; };
        let Some((path, text)) = self.open_tabs.get(idx).and_then(|t| match &t.kind {
            OpenDocumentKind::Code(ed) => Some((t.path.clone(), ed.buffer.rope.to_string())),
            _ => None,
        }) else {
            return;
        };
        if let Some(lsp) = self.lsp_client.as_mut() {
            self.lsp_doc_version = self.lsp_doc_version.saturating_add(1);
            let uri = path_to_file_uri(&path);
            let _ = lsp.did_change(&uri, self.lsp_doc_version, &text);
        }
    }

    /// Requests real LSP & VS Code Extension Host Hover at the current editor cursor position.
    pub fn trigger_lsp_hover_at_cursor(&mut self) {
        let Some(path) = self.active_open_path().cloned() else { return };
        self.ensure_lsp_started_for_path(&path);
        let Some((row, col)) = self.request_editor_provider("hov", None) else { return };
        if let Some(lsp) = self.lsp_client.as_mut() {
            let _ = lsp.request_hover(&path_to_file_uri(&path), row as u32, col as u32);
        }
    }

    /// Compiles or executes the currently active Editor file across 20+ languages
    /// (Rust, TS/JS, Python, Go, C/C++, Java, C#, PHP, Ruby, Lua, Zig, Kotlin, Dart, Swift,
    /// PowerShell, Bash, Batch, Perl, R, V, Nim, HTML browser preview) and streams output
    /// into the Bottom Terminal + Problems Panel.
    pub fn run_active_file(&mut self, compile_only: bool, cx: &mut gpui::Context<Self>) {
        // Save dirty file first so compiler/runtime always sees the latest buffer on disk
        self.save_active_tab();
        let Some(active_path) = self.active_open_path().map(|p| p.to_path_buf()) else {
            self.settings_status_toast = "Open a source file first to Run / Build.".to_string();
            return;
        };
        let ext = active_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "html" | "htm") && !compile_only {
            let uri = path_to_file_uri(&active_path);
            self.open_external_url(&uri);
            self.settings_status_toast = format!(
                "Opened {} in browser preview",
                active_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("index.html")
            );
            return;
        }
        let root = PathBuf::from(&self.project_path);
        let Some(spec) =
            vsix_ext::tasks_runner::resolve_run_or_compile_command(&active_path, &root, compile_only)
        else {
            self.settings_status_toast = format!(
                "No runner/compiler configured for `.{ext}` yet."
            );
            return;
        };
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = crate::panels::BottomPanelTab::Terminal;
        let action_verb = if compile_only { "Compiling" } else { "Running" };
        self.output_channels.push(
            "Build & Run",
            format!("[{}] {}: {}", spec.language_label, action_verb, spec.command_line),
        );
        if !compile_only {
            // Interactive ConPTY Run: supports real stdin (input(), scanf(), cin, REPLs) + ANSI colors!
            self.ensure_primary_terminal_ready();
            if let Some(pty) = &mut self.interactive_pty {
                self.terminal_split_focused = false;
                self.input_target = crate::InputTarget::TerminalInput;
                let _ = pty.write_input(&format!("{}\r\n", spec.command_line));
                return;
            }
        }
        // Build / Check (or non-PTY fallback): streams output & parses $rustc/$tsc/$gcc diagnostics into Problems Panel
        self.terminal_lines.push(format!(
            "▶ [{}] {}: {}",
            spec.language_label, action_verb, spec.command_line
        ));
        self.run_terminal_command_async(spec.command_line, cx);
    }

    pub fn reload_debug_launches(&mut self) {
        let selected = self.debug_config_name().to_string();
        self.debug_launches = match vsix_ext::launch::load(Path::new(&self.project_path)) {
            Ok(entries) => entries,
            Err(error) => {
                self.debug_console_lines.push(format!("launch.json: {error}"));
                Vec::new()
            }
        };
        if self.debug_config_idx >= 4 {
            self.debug_config_idx = self.debug_launches.iter().position(|v| v["name"] == selected).map_or(0, |index| index + 4);
        }
    }

    pub fn debug_config_count(&self) -> usize { 4 + self.debug_launches.len() }

    pub fn debug_config_name(&self) -> &str {
        match self.debug_config_idx {
            0 => "Launch Active File",
            1 => "Run All Tests (Cargo)",
            2 => "Build / Check Active File",
            3 => "Custom Launch",
            n => self.debug_launches.get(n-4).and_then(|v| v["name"].as_str()).unwrap_or("Launch Active File"),
        }
    }

    pub fn start_real_debug_session(&mut self, cx: &mut gpui::Context<Self>) {
        if self.debug_running {
            if self.debug_paused {
                if let Some(dap) = &mut self.dap_client {
                    if let Err(err) = dap.continue_exec() { self.debug_console_lines.push(err.to_string()); }
                }
            }
            return;
        }
        if self.debug_config_idx == 2 { return self.run_active_file(true, cx); }
        self.save_active_tab();
        if self.active_tab_idx.and_then(|idx| self.open_tabs.get(idx)).is_some_and(|t| t.is_dirty) {
            self.settings_status_toast = "Debug stopped because the file could not be saved.".into();
            return;
        }
        if self.debug_config_idx == 1 {
            return self.run_terminal_command_async("cargo test --workspace --lib --bins".into(), cx);
        }
        self.debug_paused = false;
        self.debug_call_stack.clear();
        self.debug_variables.clear();
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = crate::panels::BottomPanelTab::DebugConsole;
        let root = PathBuf::from(&self.project_path);
        let file = self.active_open_path().cloned();
        let configured = self.debug_config_idx.checked_sub(4).and_then(|idx| self.debug_launches.get(idx));
        let mut launch = if let Some(config) = configured {
            match vsix_ext::launch::resolve(config, &root, file.as_deref()) {
                Ok(value) => value,
                Err(err) => { self.debug_console_lines.push(err.to_string()); return; }
            }
        } else {
            let Some(program) = &file else {
                self.debug_console_lines.push("Open a file or choose a launch configuration.".into());
                return;
            };
            json!({ "program":program,"cwd":root,"noDebug":false })
        };
        let debug_type = launch["type"].as_str();
        let installed = if let Some(kind) = debug_type {
            self.vsix_runtime.debug_adapters.get(kind)
        } else {
            let ext = file.as_deref().and_then(Path::extension).and_then(|s| s.to_str()).unwrap_or_default();
            let language = self.vsix_runtime.language_for_ext(ext).unwrap_or(ext);
            self.vsix_runtime.debug_adapters.iter().find(|(_, adapter)| adapter.languages.iter().any(|id| id == language))
                .map(|(kind, adapter)| {
                    launch["type"] = Value::String(kind.clone());
                    adapter
                })
        };
        let (bin, args) = if let Some(adapter) = installed {
            (adapter.executable.clone(), adapter.args.clone())
        } else {
            let language = match launch["type"].as_str() {
                Some("python" | "debugpy") => LanguageId::Python,
                Some("go") => LanguageId::Go,
                Some("lldb" | "lldb-dap" | "codelldb") => LanguageId::Rust,
                Some(other) => { self.debug_console_lines.push(format!("No stdio adapter found for {other}.")); return; }
                None => file.as_deref().map(LanguageId::from_path).unwrap_or(LanguageId::Rust),
            };
            let Some((bin, args)) = discover_dap_adapter(language) else {
                if configured.is_some() {
                    self.debug_console_lines.push("Install a matching debug adapter for this launch configuration.".into());
                } else {
                    self.debug_console_lines.push("No debug adapter. Running the active file without debugging.".into());
                    self.run_active_file(false, cx);
                }
                return;
            };
            (bin, args.into_iter().map(str::to_owned).collect())
        };
        let pre = launch.as_object_mut().and_then(|v| v.remove("preLaunchTask")).unwrap_or_default();
        let task = match vsix_ext::launch::pre_launch_task(&pre, &root, file.as_deref()) {
            Ok(task) => task,
            Err(error) => { self.debug_console_lines.push(format!("preLaunchTask: {error}")); return; }
        };
        let pending = PendingDebug { root, bin, args, launch };
        if let Some(task) = task {
            if self.terminal_cmd_running || self.active_lsp_command.is_some() {
                self.debug_console_lines.push("Wait for the running terminal task before starting this configuration.".into());
                return;
            }
            self.debug_console_lines.push(format!("Running preLaunchTask {}", task.label));
            self.terminal_lines.push(format!("[preLaunchTask] {}", task.label));
            self.docks.active_bottom_tab = crate::panels::BottomPanelTab::Terminal;
            self.debug_running = true;
            self.pending_debug = Some(pending);
            self.stream_prepared_command(prepare_task_command(task));
        } else {
            self.launch_prepared_debug(pending);
        }
    }

    pub(super) fn launch_prepared_debug(&mut self, pending: PendingDebug) {
        let PendingDebug { bin, args, launch, .. } = pending;
        self.docks.active_bottom_tab = crate::panels::BottomPanelTab::DebugConsole;
        self.debug_running = false;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = vsix_ext::debugger::DapStdioClient::start(&bin, &args).and_then(|mut dap| {
            dap.begin_launch(launch)?;
            Ok(dap)
        });
        match result {
            Ok(dap) => {
                self.debug_running = true;
                self.dap_client = Some(dap);
                self.debug_console_lines.push(format!("Starting {} using {}", self.debug_config_name(), bin.display()));
            }
            Err(err) => self.debug_console_lines.push(format!("Debug adapter startup failed: {err}")),
        }
    }

    pub fn stop_real_debug_session(&mut self) {
        if self.pending_debug.take().is_some() { self.kill_running_terminal_process(); }
        self.debug_running = false;
        self.debug_paused = false;
        self.dap_client = None;
        self.debug_call_stack.clear();
        self.debug_variables.clear();
        self.debug_console_lines.push("■ Debug session stopped".into());
    }

    /// Creates a lightweight bounded shadow workspace checkpoint off the GPUI UI thread
    /// before an Editor AI turn and attaches it to the `UserBubble` once ready (0ms UI block!).
    pub fn create_ai_turn_checkpoint(&mut self, summary: &str, cx: &mut gpui::Context<Self>) {
        if self.is_chat_pool_active() || self.project_path.trim().is_empty() {
            return;
        }
        let root = PathBuf::from(&self.project_path);
        let store_dir = self.checkpoint_mgr.store_dir().to_path_buf();
        let thread_id = self.active_thread.id.clone();
        let turn_idx = self.active_thread.blocks.len();
        let bubble_idx = turn_idx.saturating_sub(1);
        let seq = self.checkpoint_mgr.records().len() + 1;
        let summary_owned = summary.to_string();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let snap_res = bg
                .spawn(async move {
                    storage::checkpoint::CheckpointManager::build_snapshot_off_thread(
                        &store_dir,
                        &root,
                        &thread_id,
                        turn_idx,
                        seq,
                        &summary_owned,
                    )
                })
                .await;
            if let Ok(rec) = snap_res {
                let _ = this.update(cx, |ws, cx| {
                    let cp_id = rec.id.clone();
                    ws.checkpoint_mgr.push_record(rec);
                    if let Some(agent_panel::chat::TranscriptBlock::UserBubble {
                        checkpoint_id,
                        ..
                    }) = ws.active_thread.blocks.get_mut(bubble_idx)
                    {
                        *checkpoint_id = Some(cp_id);
                    }
                    ws.sync_active_thread_to_pool();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Rewinds workspace files AND conversation back to a saved turn checkpoint, reloading
    /// open editor buffers cleanly and enabling `[ ↷ Undo Rewind ]`!
    pub fn rewind_to_checkpoint(&mut self, cp_id: &str) {
        let root = PathBuf::from(&self.project_path);
        match self
            .checkpoint_mgr
            .rewind_to(&root, cp_id, RewindMode::CodeAndConversation)
        {
            Ok(turn_idx) => {
                self.can_undo_checkpoint_rewind = true;
                if turn_idx < self.active_thread.blocks.len() {
                    self.active_thread.blocks.truncate(turn_idx.max(1));
                }
                // Reload open code tabs from rewound disk state
                for tab in &mut self.open_tabs {
                    if let OpenDocumentKind::Code(ed) = &mut tab.kind {
                        if let Ok(fresh) = std::fs::read_to_string(&tab.path) {
                            ed.buffer = editor_core::TextBuffer::from_str(ed.buffer.id, &fresh);
                            ed.invalidate_horizontal_extent();
                            tab.is_dirty = false;
                        }
                    }
                }
                let _ = self.explorer.refresh();
                self.refresh_git_state();
                self.sync_active_thread_to_pool();
                self.checkpoint_toast = format!("Rewound workspace to checkpoint `{cp_id}` (Undo available)");
            }
            Err(e) => {
                self.checkpoint_toast = format!("Rewind failed: {e}");
            }
        }
    }

    pub fn undo_last_checkpoint_rewind(&mut self) {
        let root = PathBuf::from(&self.project_path);
        match self.checkpoint_mgr.undo_rewind(&root) {
            Ok(true) => {
                self.can_undo_checkpoint_rewind = false;
                for tab in &mut self.open_tabs {
                    if let OpenDocumentKind::Code(ed) = &mut tab.kind {
                        if let Ok(fresh) = std::fs::read_to_string(&tab.path) {
                            ed.buffer = editor_core::TextBuffer::from_str(ed.buffer.id, &fresh);
                            ed.invalidate_horizontal_extent();
                            tab.is_dirty = false;
                        }
                    }
                }
                let _ = self.explorer.refresh();
                self.refresh_git_state();
                self.checkpoint_toast = "Restored workspace forward (Undo Rewind complete)".to_string();
            }
            Ok(false) => {
                self.can_undo_checkpoint_rewind = false;
            }
            Err(e) => {
                self.checkpoint_toast = format!("Undo Rewind failed: {e}");
            }
        }
    }

    /// Returns enabled workspace `.mcp.json` stdio MCP servers (respecting `settings.disabled_mcp_servers`)
    /// so BYOK and ACP can discover & invoke real MCP tools.
    pub fn enabled_mcp_server_specs(&self) -> Vec<(String, String, Vec<String>)> {
        let broker = agent_skills::mcp::McpClientBroker::load_workspace_mcp_json(Path::new(
            &self.project_path,
        ));
        broker
            .servers
            .into_iter()
            .filter(|s| {
                s.enabled
                    && !s.command.trim().is_empty()
                    && !self
                        .settings
                        .disabled_mcp_servers
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(&s.name))
            })
            .map(|s| (s.name, s.command, s.args))
            .collect()
    }
}
