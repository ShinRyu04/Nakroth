//! Live LSP Client, Real DAP Debugger Session, Shadow Checkpoint/Rewind, and Real MCP Stdio Runtime.

use crate::{NakrothRootWindow, OpenDocumentKind};
use lang::lsp::{default_server_spec, discover_server_binary, LspStdioClient};
use lang::LanguageId;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use storage::checkpoint::RewindMode;

pub(super) use lang::lsp::file_uri as path_to_file_uri;

const TYPESCRIPT_SERVER: &str = "typescript-language-server";

fn tsrs_supports_options(options: &Value) -> bool {
    let resolution = options["moduleResolution"].as_str().map(str::to_ascii_lowercase);
    let module = options["module"].as_str().map(str::to_ascii_lowercase);
    options["baseUrl"].is_null()
        && !matches!(resolution.as_deref(), Some("node" | "node10" | "classic"))
        && !(resolution.is_none() && matches!(module.as_deref(), Some("amd" | "umd" | "system" | "none")))
        && options["plugins"].as_array().is_none_or(Vec::is_empty)
}

fn tsrs_compatible(root: &Path) -> bool {
    fn load(file: &Path, root: &Path, budget: &mut usize) -> Option<Value> {
        *budget = budget.checked_sub(1)?;
        let file = file.canonicalize().ok()?;
        if !file.starts_with(root) || !file.is_file() || file.metadata().ok()?.len() > 1024 * 1024 { return None; }
        let text = std::fs::read_to_string(&file).ok()?;
        let data: Value = serde_json::from_str(&theme_core::strip_jsonc(text.trim_start_matches('\u{feff}'))).ok()?;
        let mut options = json!({});
        let bases = match &data["extends"] {
            Value::Null => &[][..],
            Value::Array(bases) => &bases[..],
            base => std::slice::from_ref(base),
        };
        for base in bases {
            let name = base.as_str()?;
            if !name.starts_with('.') { return None; }
            let mut path = file.parent()?.join(name);
            if !path.is_file() { path.as_mut_os_string().push(".json"); }
            let inherited = load(&path, root, budget)?;
            options.as_object_mut()?.extend(inherited.as_object()?.clone());
        }
        if let Some(own) = data["compilerOptions"].as_object() { options.as_object_mut()?.extend(own.clone()); }
        Some(options)
    }
    let Ok(root) = root.canonicalize() else { return false };
    ["tsconfig.json", "jsconfig.json"].iter().all(|name| {
        let file = root.join(name);
        !file.exists() || load(&file, &root, &mut 16).is_some_and(|options| tsrs_supports_options(&options))
    })
}

#[cfg(test)]
#[test]
fn tsrs_routing_respects_legacy_options_plugins_and_mdx() {
    assert!(tsrs_supports_options(&json!({"moduleResolution":"bundler"})));
    for options in [json!({"baseUrl":"."}), json!({"moduleResolution":"Node10"}),
        json!({"module":"AMD"}), json!({"plugins":[{"name":"custom"}]})] {
        assert!(!tsrs_supports_options(&options));
    }
    assert_eq!(server_for_path(Path::new("example.tsx")).unwrap().binary_name, TYPESCRIPT_SERVER);
    assert_eq!(server_for_path(Path::new("example.MDX")).unwrap().binary_name, "mdx-language-server");
    assert_eq!(server_for_path(Path::new("example.blood")).unwrap().args, &["lsp"]);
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

pub(super) fn server_for_path(path: &Path) -> Option<lang::lsp::LspServerSpec> {
    let language = LanguageId::from_path(path);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "blood" => Some(lang::lsp::LspServerSpec { language, binary_name: "blood", args: &["lsp"] }),
        "mdx" => Some(lang::lsp::LspServerSpec { language, binary_name: "mdx-language-server", args: &["--stdio"] }),
        _ => default_server_spec(language),
    }
}

pub(super) fn lsp_for_path<'a>(clients: &'a mut std::collections::BTreeMap<&'static str, LspStdioClient>, path: &Path) -> Option<&'a mut LspStdioClient> {
    let server = clients.get_mut(server_for_path(path)?.binary_name)?;
    server.has_document(&path_to_file_uri(path)).then_some(server)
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

pub(super) fn prepare_task_command(task: vsix_ext::launch::BeforeLaunch) -> std::process::Command {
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

const NODE_ADAPTERS: &[&str] = &["pwa-node", "node", "node2", "legacy-node2"];

fn uses_node_adapter(lang: LanguageId) -> bool {
    matches!(lang, LanguageId::JavaScript | LanguageId::Jsx | LanguageId::TypeScript | LanguageId::Tsx)
}

fn installed_debug_adapter<'a>(
    runtime: &'a vsix_ext::runtime::VsixLanguageRuntime,
    requested: Option<&str>,
    ext: &str,
) -> Option<(&'a String, &'a vsix_ext::runtime::DebugAdapter)> {
    let adapters = &runtime.debug_adapters;
    let node = || NODE_ADAPTERS.iter().find_map(|kind| adapters.get_key_value(*kind));
    if let Some(kind) = requested {
        return adapters.get_key_value(kind).or_else(|| {
            if NODE_ADAPTERS.contains(&kind) { node() } else { None }
        });
    }
    let language = runtime.language_for_ext(ext).unwrap_or(ext);
    let javascript = uses_node_adapter(LanguageId::from_ext(ext));
    if javascript {
        if let Some(adapter) = node() { return Some(adapter); }
    }
    adapters.iter().find(|(kind, adapter)| {
        let browser = matches!(kind.as_str(), "chrome" | "pwa-chrome" | "msedge" | "pwa-msedge" | "firefox");
        !(javascript && browser) && adapter.languages.iter().any(|id| id == language)
    })
}

/// Discovers a real installed DAP adapter binary on PATH or standard install dirs.
fn discover_dap_adapter(lang: LanguageId) -> Option<(PathBuf, Vec<&'static str>)> {
    let candidates: &[(&str, &[&str])] = match lang {
        LanguageId::Python => &[("debugpy-adapter", &[]), ("python", &["-m", "debugpy.adapter"])],
        LanguageId::Go => &[("dlv", &["dap"])],
        lang if uses_node_adapter(lang) => return None,
        _ => &[("codelldb", &[]), ("lldb-dap", &[]), ("lldb-vscode", &[])],
    };
    for (bin, args) in candidates {
        if let Some(found) = crate::persistent_agent::resolve_cli_path_cached(bin) {
            return Some((found, args.to_vec()));
        }
    }
    None
}

#[cfg(test)]
mod nk05_tests {
    use super::*;
    use vsix_ext::runtime::{DebugAdapter, VsixLanguageRuntime};

    #[test]
    fn nk05_active_js_and_node_aliases_prefer_node_stdio() {
        let mut runtime = VsixLanguageRuntime::default();
        let adapter = DebugAdapter {
            extension_id: "test.node".into(), executable: "node".into(),
            args: vec!["out/src/nodeDebug.js".into()], languages: vec![],
        };
        runtime.debug_adapters.insert("chrome".into(), DebugAdapter {
            languages: vec!["javascript".into()], ..adapter.clone()
        });
        runtime.debug_adapters.insert("legacy-node2".into(), adapter.clone());
        for requested in [None, Some("node"), Some("pwa-node"), Some("node2")] {
            let (kind, selected) = installed_debug_adapter(&runtime, requested, "cjs").unwrap();
            assert_eq!(kind, "legacy-node2");
            assert_eq!(selected.args, ["out/src/nodeDebug.js"]);
        }
        runtime.debug_adapters.insert("node".into(), adapter.clone());
        runtime.debug_adapters.insert("pwa-node".into(), adapter);
        assert_eq!(installed_debug_adapter(&runtime, Some("node"), "js").unwrap().0, "node");
        assert_eq!(installed_debug_adapter(&runtime, Some("chrome"), "js").unwrap().0, "chrome");
        assert!(installed_debug_adapter(&runtime, Some("other"), "js").is_none());
    }

    #[test]
    fn nk05_no_native_fallback() {
        for lang in [LanguageId::JavaScript, LanguageId::Jsx, LanguageId::TypeScript, LanguageId::Tsx] {
            assert!(discover_dap_adapter(lang).is_none());
        }
    }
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

pub(super) fn append_node_output(buffer: &mut String, chunk: &str) {
    buffer.push_str(chunk);
    if buffer.len() > 65536 {
        let start = buffer.ceil_char_boundary(buffer.len() - 32768);
        buffer.drain(..start);
    }
}

impl NakrothRootWindow {
    pub(super) fn report_node_problem(&mut self, problem: Option<vsix_ext::tasks_runner::MatchedProblem>) {
        if let Some(previous) = self.node_problem.take() {
            if let Some(index) = self.problems.iter().position(|item| item == &previous) {
                self.problems.remove(index);
            }
        }
        if let Some(problem) = problem {
            if !self.problems.contains(&problem) {
                self.problems.push(problem.clone());
                self.node_problem = Some(problem);
            }
        }
        self.status.error_count = self.problems.iter().filter(|item| item.severity == "error").count();
        self.status.warning_count = self.problems.len() - self.status.error_count;
    }

    pub fn ensure_lsp_started_for_path(&mut self, path: &Path) {
        let Some(spec) = server_for_path(path) else { return };
        let key = spec.binary_name;
        if self.settings.disabled_lsp_servers.iter().any(|d| d.eq_ignore_ascii_case(key)) { return; }
        if !self.lsp_clients.contains_key(key) {
            let root = PathBuf::from(&self.project_path);
            let root_uri = path_to_file_uri(&root);
            if root_uri.is_empty() { return; }
            if key == TYPESCRIPT_SERVER && !self.tsrs_failed
                && !self.settings.disabled_lsp_servers.iter().any(|d| d.eq_ignore_ascii_case("tsrs"))
            {
                if let Some(bin) = discover_server_binary("tsrs", None).filter(|_| tsrs_compatible(&root)) {
                    match LspStdioClient::start(bin, &["--lsp"], &root_uri) {
                        Ok(client) => { self.lsp_clients.insert(key, client); }
                        Err(e) => {
                            self.tsrs_failed = true;
                            self.output_channels.push("LSP", format!("TSRS unavailable: {e}"));
                        }
                    }
                }
            }
            if !self.lsp_clients.contains_key(key) {
                let local = (!matches!(key, "blood" | "mdx-language-server")).then_some(root.as_path());
                let Some(bin) = discover_server_binary(key, local) else { return };
                match LspStdioClient::start(bin, spec.args, &root_uri) {
                    Ok(client) => { self.lsp_clients.insert(key, client); }
                    Err(e) => {
                        self.output_channels.push("LSP", format!("LSP start skipped: {e}"));
                        return;
                    }
                }
            }
        }
        self.sync_lsp_buffers(Some(key));
    }

    pub(super) fn sync_lsp_buffers(&mut self, only: Option<&str>) {
        if self.lsp_clients.is_empty() { return; }
        for tab in &self.open_tabs {
            let OpenDocumentKind::Code(ed) = &tab.kind else { continue };
            let Some(spec) = server_for_path(&tab.path) else { continue };
            if only.is_some_and(|key| key != spec.binary_name) { continue; }
            let Some(client) = self.lsp_clients.get_mut(spec.binary_name) else { continue };
            let uri = path_to_file_uri(&tab.path);
            if uri.is_empty() { continue; }
            let language = match spec.binary_name {
                "blood" => "blood",
                "mdx-language-server" => "mdx",
                _ => lang_id_str(spec.language),
            };
            if let Err(e) = client.sync_document(&uri, language, ed.buffer.version, || ed.buffer.rope.to_string()) {
                self.output_channels.push("LSP", format!("Document sync failed: {e}"));
            }
        }
    }

    pub fn notify_lsp_active_tab_changed(&mut self) {
        self.sync_lsp_buffers(None);
    }

    pub(super) fn clear_lsp_problems(&mut self, server: Option<&str>, path: Option<&Path>) {
        let prefix = server.map(|name| format!("[LSP {name}] ")).unwrap_or_else(|| "[LSP ".into());
        self.problems.retain(|p| !p.message.starts_with(&prefix) || path.is_some_and(|path| p.file != path));
        self.status.error_count = self.problems.iter().filter(|p| p.severity == "error").count();
        self.status.warning_count = self.problems.iter().filter(|p| p.severity == "warning").count();
    }

    pub(super) fn remove_failed_lsp(&mut self, name: &str) {
        self.clear_lsp_problems(Some(name), None);
        let Some(client) = self.lsp_clients.remove(name) else { return };
        let fallback = client.binary_name().eq_ignore_ascii_case("tsrs");
        std::thread::spawn(move || drop(client));
        if fallback {
            self.tsrs_failed = true;
            if let Some(path) = self.open_tabs.iter().find(|t| {
                server_for_path(&t.path).is_some_and(|spec| spec.binary_name == TYPESCRIPT_SERVER)
            }).map(|t| t.path.clone()) {
                self.ensure_lsp_started_for_path(&path);
            }
        }
    }

    /// Requests real LSP & VS Code Extension Host Hover at the current editor cursor position.
    pub fn trigger_lsp_hover_at_cursor(&mut self) {
        let Some(path) = self.active_open_path().cloned() else { return };
        self.ensure_lsp_started_for_path(&path);
        let Some((row, col)) = self.request_editor_provider("hov", None) else { return };
        if let Some(lsp) = lsp_for_path(&mut self.lsp_clients, &path) {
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
        if self.active_tab_idx.and_then(|idx| self.open_tabs.get(idx)).is_some_and(|t| {
            t.is_dirty || self.disk_conflicts.iter().any(|c| c.path == t.path)
        }) {
            self.settings_status_toast = "Run stopped because the file could not be saved.".into();
            return;
        }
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
            self.browser.open_html(active_path);
            self.settings_status_toast = "Requesting HTML preview…".into();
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
        let javascript = spec.language_label == "JavaScript";
        if javascript {
            if self.has_extension_task() || self.terminal_cmd_running || self.pending_debug.is_some() || self.active_lsp_command.is_some() {
                self.settings_status_toast = "Wait for the current task to finish before running JavaScript.".into();
                return;
            }
            self.report_node_problem(None);
        }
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
                match pty.write_input(&format!("{}\r\n", spec.command_line)) {
                    Ok(()) if javascript => pty.begin_node_output(),
                    Ok(()) => {}
                    Err(err) => {
                        self.settings_status_toast = format!("Run failed: {err}");
                        self.output_channels.push("Build & Run", self.settings_status_toast.clone());
                    }
                }
                return;
            }
        }
        // Build / Check (or non-PTY fallback): streams output & parses $rustc/$tsc/$gcc diagnostics into Problems Panel
        self.terminal_lines.push(format!(
            "▶ [{}] {}: {}",
            spec.language_label, action_verb, spec.command_line
        ));
        if javascript {
            let mut command = crate::hidden_command("node");
            if compile_only { command.arg("--check"); }
            command.arg("--").arg(active_path).current_dir(root);
            self.output_selected_channel = "Build & Run".into();
            self.docks.active_bottom_tab = crate::panels::BottomPanelTab::Output;
            self.stream_prepared_command(command);
            self.node_build_output = Some(String::new());
        } else {
            self.run_terminal_command_async(spec.command_line, cx);
        }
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
        if self.active_tab_idx.and_then(|idx| self.open_tabs.get(idx)).is_some_and(|t| {
            t.is_dirty || self.disk_conflicts.iter().any(|c| c.path == t.path)
        }) {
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
            json!({ "request":"launch", "program":program,"cwd":root,"noDebug":false })
        };
        let debug_type = launch["type"].as_str();
        if configured.is_some() && debug_type.is_none() {
            self.debug_console_lines.push("Launch configuration requires a debugger type.".into());
            return;
        }
        let ext = file.as_deref().and_then(Path::extension).and_then(|s| s.to_str()).unwrap_or_default();
        let installed = installed_debug_adapter(&self.vsix_runtime, debug_type, ext);
        let (bin, args) = if let Some((kind, adapter)) = installed {
            launch["type"] = Value::String(kind.clone());
            (adapter.executable.clone(), adapter.args.clone())
        } else {
            let language = match launch["type"].as_str() {
                Some(kind) if NODE_ADAPTERS.contains(&kind) => LanguageId::JavaScript,
                Some("python" | "debugpy") => LanguageId::Python,
                Some("go") => LanguageId::Go,
                Some("lldb" | "lldb-dap" | "codelldb") => LanguageId::Rust,
                Some(other) => { self.debug_console_lines.push(format!("No stdio adapter found for {other}.")); return; }
                None => file.as_deref().map(LanguageId::from_path).unwrap_or(LanguageId::Rust),
            };
            let Some((bin, args)) = discover_dap_adapter(language) else {
                if uses_node_adapter(language) {
                    self.debug_console_lines.push("No Node.js stdio debug adapter found. Enable a compatible debugger extension or run the file without debugging.".into());
                } else if configured.is_some() {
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
            if self.has_extension_task() || self.terminal_cmd_running || self.active_lsp_command.is_some() {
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
                for idx in (0..self.open_tabs.len()).rev() {
                    if self.open_tabs[idx].path.starts_with(&root) {
                        self.reconcile_disk(idx, false);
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
                for idx in (0..self.open_tabs.len()).rev() {
                    if self.open_tabs[idx].path.starts_with(&root) {
                        self.reconcile_disk(idx, false);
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
