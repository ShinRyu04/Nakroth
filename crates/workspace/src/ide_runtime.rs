//! Live LSP Client, Real DAP Debugger Session, Shadow Checkpoint/Rewind, and Real MCP Stdio Runtime.

use crate::{NakrothRootWindow, OpenDocumentKind};
use lang::lsp::{default_server_spec, discover_server_binary, LspStdioClient};
use lang::LanguageId;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use storage::checkpoint::RewindMode;

fn path_to_file_uri(p: &Path) -> String {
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
        let Some(idx) = self.active_tab_idx else { return; };
        let Some((path, pt, full_text)) = self.open_tabs.get(idx).and_then(|t| match &t.kind {
            OpenDocumentKind::Code(ed) => Some((
                t.path.clone(),
                ed.active_point(),
                ed.buffer.slice_bytes(0..ed.buffer.len_bytes()),
            )),
            _ => None,
        }) else {
            return;
        };
        if self.node_ext_host.is_none() && !self.vsix_runtime.js_extensions().is_empty() {
            self.ensure_lazy_node_ext_host();
        }
        if let Some(host) = &self.node_ext_host {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let lang_id = self
                .vsix_runtime
                .language_for_ext(&ext)
                .unwrap_or(ext.as_str());
            self.ext_completion_req_seq = self.ext_completion_req_seq.wrapping_add(1);
            let req_id = format!("hov-{}", self.ext_completion_req_seq);
            host.request_hover(&req_id, &path, lang_id, &full_text, pt.row, pt.column);
        }
        self.ensure_lsp_started_for_path(&path);
        if let Some(lsp) = self.lsp_client.as_mut() {
            let uri = path_to_file_uri(&path);
            let _ = lsp.request_hover(&uri, pt.row as u32, pt.column as u32);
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

    /// Starts a real DAP Debug Adapter session if installed (`codelldb`/`lldb-dap`/`debugpy`/`dlv`),
    /// sending `initialize`, all enabled `debug_breakpoints`, and `launch`, with real build/run
    /// streaming into the Debug Console (supports all 20+ languages via `resolve_run_or_compile_command`).
    pub fn start_real_debug_session(&mut self, cx: &mut gpui::Context<Self>) {
        self.save_active_tab();
        let root = PathBuf::from(&self.project_path);
        let resolved_active_cmd = self
            .active_open_path()
            .and_then(|p| vsix_ext::tasks_runner::resolve_run_or_compile_command(p, &root, false))
            .map(|s| s.command_line)
            .unwrap_or_else(|| "cargo run".to_string());
        let resolved_check_cmd = self
            .active_open_path()
            .and_then(|p| vsix_ext::tasks_runner::resolve_run_or_compile_command(p, &root, true))
            .map(|s| s.command_line)
            .unwrap_or_else(|| "cargo check".to_string());
        let configs = [
            ("Launch Active File", resolved_active_cmd.as_str()),
            ("Cargo Test (workspace)", "cargo test -- --nocapture"),
            ("Build / Check Active File", resolved_check_cmd.as_str()),
            ("Custom Launch", resolved_active_cmd.as_str()),
        ];
        let active_cfg = configs[self.debug_config_idx % configs.len()];
        self.debug_running = true;
        self.debug_paused = false;
        self.debug_call_stack.clear();
        self.debug_variables.clear();
        self.docks.bottom_visible = true;
        self.docks.active_bottom_tab = crate::panels::BottomPanelTab::DebugConsole;
        self.debug_console_lines
            .push(format!("▶ Starting debug session: {} ({})", active_cfg.0, active_cfg.1));

        let lang = self
            .active_open_path()
            .map(|p| LanguageId::from_path(p))
            .unwrap_or(LanguageId::Rust);
        if let Some((adapter_bin, adapter_args)) = discover_dap_adapter(lang) {
            match vsix_ext::debugger::DapStdioClient::start(&adapter_bin, &adapter_args) {
                Ok(mut dap) => {
                    let _ = dap.initialize();
                    // Sync all enabled breakpoints grouped by file path
                    let mut by_file: std::collections::BTreeMap<String, Vec<usize>> =
                        std::collections::BTreeMap::new();
                    for (f, line, enabled) in &self.debug_breakpoints {
                        if *enabled {
                            by_file.entry(f.clone()).or_default().push(*line);
                        }
                    }
                    for (file, lines) in by_file {
                        let _ = dap.set_breakpoints(&file, &lines);
                    }
                    let target = self
                        .active_open_path()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| self.project_path.clone());
                    let _ = dap.launch(&target);
                    self.dap_client = Some(dap);
                    self.debug_console_lines.push(format!(
                        "✓ Connected live DAP adapter: {}",
                        adapter_bin.display()
                    ));
                    return;
                }
                Err(e) => {
                    self.debug_console_lines
                        .push(format!("DAP adapter fallback ({e}) — running via terminal runner"));
                }
            }
        } else {
            self.debug_console_lines.push(
                "No native DAP binary (`codelldb`/`lldb-dap`/`debugpy`/`dlv`) on PATH — running build/test target in terminal.".into(),
            );
        }
        self.run_terminal_command_async(active_cfg.1.to_string(), cx);
    }

    pub fn stop_real_debug_session(&mut self) {
        self.debug_running = false;
        self.debug_paused = false;
        self.dap_client = None;
        self.debug_call_stack.clear();
        self.debug_variables.clear();
        self.kill_running_terminal_process();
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
