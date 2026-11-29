use crate::LanguageId;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspPosition {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspDiagnostic {
    pub file: PathBuf,
    pub range: LspRange,
    pub severity: DiagnosticSeverity,
    pub code: Option<String>,
    pub source: Option<String>,
    pub message: String,
}

impl LspDiagnostic {
    pub fn format_for_ai_fix(&self, code_snippet: &str) -> String {
        format!(
            "Fix this {:?} in `{}` at line {} col {}:\n> {}\n\n```code\n{}\n```",
            self.severity,
            self.file.display(),
            self.range.start.line + 1,
            self.range.start.character + 1,
            self.message,
            code_snippet
        )
    }
}

#[derive(Debug, Default)]
pub struct DiagnosticStore {
    by_file: HashMap<PathBuf, Vec<LspDiagnostic>>,
}

impl DiagnosticStore {
    pub fn publish(&mut self, file: PathBuf, diagnostics: Vec<LspDiagnostic>) {
        if diagnostics.is_empty() {
            self.by_file.remove(&file);
        } else {
            self.by_file.insert(file, diagnostics);
        }
    }

    pub fn for_file(&self, file: &Path) -> &[LspDiagnostic] {
        self.by_file.get(file).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn all(&self) -> Vec<&LspDiagnostic> {
        self.by_file.values().flat_map(|v| v.iter()).collect()
    }

    pub fn counts(&self) -> (usize, usize) {
        let mut errors = 0;
        let mut warnings = 0;
        for d in self.by_file.values().flat_map(|v| v.iter()) {
            match d.severity {
                DiagnosticSeverity::Error => errors += 1,
                DiagnosticSeverity::Warning => warnings += 1,
                _ => {}
            }
        }
        (errors, warnings)
    }
}

/// Frames a JSON-RPC 2.0 LSP message with `Content-Length` header.
pub fn encode_lsp_message(payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    out
}

/// Parses one complete JSON-RPC 2.0 LSP frame from a byte buffer, returning `(Value, consumed_bytes)`.
pub fn decode_lsp_message(buf: &[u8]) -> Result<Option<(Value, usize)>> {
    let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Ok(None);
    };
    let header_str = std::str::from_utf8(&buf[..header_end])?;
    let mut content_len: Option<usize> = None;
    for line in header_str.lines() {
        if let Some(rest) = line.strip_prefix("Content-Length:") {
            content_len = rest.trim().parse::<usize>().ok();
        }
    }
    let len = content_len.ok_or_else(|| anyhow!("missing Content-Length header"))?;
    let body_start = header_end + 4;
    if buf.len() < body_start + len {
        return Ok(None);
    }
    let val: Value = serde_json::from_slice(&buf[body_start..body_start + len])?;
    Ok(Some((val, body_start + len)))
}

#[derive(Debug, Clone)]
pub struct LspServerSpec {
    pub language: LanguageId,
    pub binary_name: &'static str,
    pub args: &'static [&'static str],
}

pub fn default_server_spec(lang: LanguageId) -> Option<LspServerSpec> {
    match lang {
        LanguageId::Rust => Some(LspServerSpec {
            language: lang,
            binary_name: "rust-analyzer",
            args: &[],
        }),
        LanguageId::TypeScript | LanguageId::Tsx | LanguageId::JavaScript | LanguageId::Jsx => {
            Some(LspServerSpec {
                language: lang,
                binary_name: "typescript-language-server",
                args: &["--stdio"],
            })
        }
        LanguageId::Python => Some(LspServerSpec {
            language: lang,
            binary_name: "pyright-langserver",
            args: &["--stdio"],
        }),
        LanguageId::Go => Some(LspServerSpec {
            language: lang,
            binary_name: "gopls",
            args: &[],
        }),
        LanguageId::C | LanguageId::Cpp => Some(LspServerSpec {
            language: lang,
            binary_name: "clangd",
            args: &[],
        }),
        LanguageId::Zig => Some(LspServerSpec {
            language: lang,
            binary_name: "zls",
            args: &[],
        }),
        LanguageId::Lua => Some(LspServerSpec {
            language: lang,
            binary_name: "lua-language-server",
            args: &[],
        }),
        _ => None,
    }
}

pub fn discover_server_binary(binary_name: &str, workspace_root: Option<&Path>) -> Option<PathBuf> {
    let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
    if let Some(root) = workspace_root {
        let local_candidates = [
            root.join("node_modules/.bin").join(format!("{binary_name}.cmd")),
            root.join("node_modules/.bin").join(binary_name),
            root.join(".venv/Scripts").join(format!("{binary_name}{exe_suffix}")),
            root.join(".venv/bin").join(binary_name),
        ];
        for c in local_candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for ext in [exe_suffix, ".cmd", ".bat", ""] {
                let candidate = dir.join(format!("{binary_name}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct LspCatalogEntry {
    pub language: LanguageId,
    pub label: &'static str,
    pub binary_name: &'static str,
    pub args: &'static [&'static str],
    pub install_cmd: &'static str,
    pub update_cmd: &'static str,
    pub vsix_prefixes: &'static [&'static str],
}

#[derive(Debug, Clone)]
pub struct DiscoveredLspServer {
    pub language: LanguageId,
    pub label: String,
    pub binary_name: String,
    pub install_cmd: String,
    pub update_cmd: String,
    pub resolved_path: Option<PathBuf>,
    pub source: String,
}

pub fn builtin_lsp_catalog() -> &'static [LspCatalogEntry] {
    &[
        LspCatalogEntry {
            language: LanguageId::Rust,
            label: "Rust",
            binary_name: "rust-analyzer",
            args: &[],
            install_cmd: "rustup component add rust-analyzer",
            update_cmd: "rustup update; rustup component add rust-analyzer",
            vsix_prefixes: &["rust-lang.rust-analyzer"],
        },
        LspCatalogEntry {
            language: LanguageId::TypeScript,
            label: "TypeScript / JS",
            binary_name: "typescript-language-server",
            args: &["--stdio"],
            install_cmd: "npm install -g typescript typescript-language-server",
            update_cmd: "npm install -g typescript@latest typescript-language-server@latest",
            vsix_prefixes: &["ms-vscode.vscode-typescript-next", "dbaeumer.vscode-eslint"],
        },
        LspCatalogEntry {
            language: LanguageId::Python,
            label: "Python (Pyright)",
            binary_name: "pyright-langserver",
            args: &["--stdio"],
            install_cmd: "npm install -g pyright",
            update_cmd: "npm install -g pyright@latest",
            vsix_prefixes: &["ms-python.vscode-pylance", "ms-python.python", "detachhead.basedpyright"],
        },
        LspCatalogEntry {
            language: LanguageId::Go,
            label: "Go (gopls)",
            binary_name: "gopls",
            args: &[],
            install_cmd: "go install golang.org/x/tools/gopls@latest",
            update_cmd: "go install golang.org/x/tools/gopls@latest",
            vsix_prefixes: &["golang.go"],
        },
        LspCatalogEntry {
            language: LanguageId::Cpp,
            label: "C / C++ (clangd)",
            binary_name: "clangd",
            args: &[],
            install_cmd: "winget install --id LLVM.LLVM -e",
            update_cmd: "winget upgrade --id LLVM.LLVM -e",
            vsix_prefixes: &["llvm-vs-code-extensions.vscode-clangd"],
        },
        LspCatalogEntry {
            language: LanguageId::Zig,
            label: "Zig (zls)",
            binary_name: "zls",
            args: &[],
            install_cmd: "winget install --id zigtools.zls -e",
            update_cmd: "winget upgrade --id zigtools.zls -e",
            vsix_prefixes: &["ziglang.vscode-zig"],
        },
        LspCatalogEntry {
            language: LanguageId::Lua,
            label: "Lua",
            binary_name: "lua-language-server",
            args: &[],
            install_cmd: "winget install --id LuaLS.lua-language-server -e",
            update_cmd: "winget upgrade --id LuaLS.lua-language-server -e",
            vsix_prefixes: &["sumneko.lua"],
        },
    ]
}

fn find_binary_in_dir_bounded(dir: &Path, binary_name: &str, max_depth: usize) -> Option<PathBuf> {
    let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let targets: Vec<String> = [exe_suffix, ".cmd", ".bat", ""]
        .iter()
        .map(|ext| format!("{binary_name}{ext}").to_ascii_lowercase())
        .collect();
    while let Some((cur, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if targets.iter().any(|t| t == &fname) {
                    return Some(p);
                }
            } else if p.is_dir() && depth < max_depth {
                stack.push((p, depth + 1));
            }
        }
    }
    None
}

pub fn discover_server_in_vsix(
    binary_name: &str,
    vsix_prefixes: &[&str],
    vsix_extensions_dir: &Path,
) -> Option<PathBuf> {
    let rd = std::fs::read_dir(vsix_extensions_dir).ok()?;
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if vsix_prefixes
            .iter()
            .any(|pref| folder_lower.starts_with(&pref.to_ascii_lowercase()))
        {
            if let Some(found) = find_binary_in_dir_bounded(&path, binary_name, 3) {
                return Some(found);
            }
        }
    }
    None
}

pub fn discover_all_lsp_servers(
    workspace_root: Option<&Path>,
    vsix_extensions_dir: Option<&Path>,
) -> Vec<DiscoveredLspServer> {
    builtin_lsp_catalog()
        .iter()
        .map(|entry| {
            if let Some(p) = discover_server_binary(entry.binary_name, workspace_root) {
                let src = if workspace_root.is_some_and(|r| p.starts_with(r)) {
                    "workspace".to_string()
                } else {
                    "PATH".to_string()
                };
                return DiscoveredLspServer {
                    language: entry.language,
                    label: entry.label.to_string(),
                    binary_name: entry.binary_name.to_string(),
                    install_cmd: entry.install_cmd.to_string(),
                    update_cmd: entry.update_cmd.to_string(),
                    resolved_path: Some(p),
                    source: src,
                };
            }
            if let Some(vsix_dir) = vsix_extensions_dir {
                if let Some(p) =
                    discover_server_in_vsix(entry.binary_name, entry.vsix_prefixes, vsix_dir)
                {
                    return DiscoveredLspServer {
                        language: entry.language,
                        label: entry.label.to_string(),
                        binary_name: entry.binary_name.to_string(),
                        install_cmd: entry.install_cmd.to_string(),
                        update_cmd: entry.update_cmd.to_string(),
                        resolved_path: Some(p),
                        source: ".vsix extension".to_string(),
                    };
                }
            }
            DiscoveredLspServer {
                language: entry.language,
                label: entry.label.to_string(),
                binary_name: entry.binary_name.to_string(),
                install_cmd: entry.install_cmd.to_string(),
                update_cmd: entry.update_cmd.to_string(),
                resolved_path: None,
                source: "Not installed".to_string(),
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct ManagedLspSession {
    pub language: LanguageId,
    pub root: PathBuf,
    pub binary: Option<PathBuf>,
    pub open_documents: usize,
    pub last_active: Instant,
    pub next_request_id: u64,
}

pub struct LspSupervisor {
    pub sessions: HashMap<(LanguageId, PathBuf), ManagedLspSession>,
    pub diagnostics: DiagnosticStore,
    pub idle_shutdown_after: Duration,
}

impl Default for LspSupervisor {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
            diagnostics: DiagnosticStore::default(),
            idle_shutdown_after: Duration::from_secs(300), // 5 minutes
        }
    }
}

impl LspSupervisor {
    pub fn on_document_open(&mut self, lang: LanguageId, root: PathBuf) -> Option<Value> {
        let key = (lang, root.clone());
        let session = self.sessions.entry(key).or_insert_with(|| {
            let binary = default_server_spec(lang)
                .and_then(|s| discover_server_binary(s.binary_name, Some(&root)));
            ManagedLspSession {
                language: lang,
                root: root.clone(),
                binary,
                open_documents: 0,
                last_active: Instant::now(),
                next_request_id: 1,
            }
        });
        session.open_documents += 1;
        session.last_active = Instant::now();
        let req_id = session.next_request_id;
        session.next_request_id += 1;
        Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": "initialize",
            "params": {
                "rootUri": format!("file:///{}", root.display().to_string().replace('\\', "/")),
                "capabilities": {}
            }
        }))
    }

    pub fn on_document_close(&mut self, lang: LanguageId, root: &Path) {
        if let Some(sess) = self.sessions.get_mut(&(lang, root.to_path_buf())) {
            sess.open_documents = sess.open_documents.saturating_sub(1);
            sess.last_active = Instant::now();
        }
    }

    /// Reaps idle language servers whose open document count is 0 for > `idle_shutdown_after`.
    pub fn reap_idle_sessions(&mut self) -> Vec<(LanguageId, PathBuf)> {
        let cutoff = self.idle_shutdown_after;
        let to_remove: Vec<(LanguageId, PathBuf)> = self
            .sessions
            .iter()
            .filter(|(_, s)| s.open_documents == 0 && s.last_active.elapsed() >= cutoff)
            .map(|(k, _)| k.clone())
            .collect();
        for key in &to_remove {
            self.sessions.remove(key);
        }
        to_remove
    }
}

#[derive(Debug, Clone)]
pub enum LspEvent {
    Initialized,
    Diagnostics {
        uri: String,
        items: Vec<LspDiagnostic>,
    },
    Completions(Vec<String>),
    Hover(String),
    Definition {
        uri: String,
        line: u32,
        character: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingLspRequest {
    Initialize,
    Completion,
    Hover,
    Definition,
}

/// Pure-std JSON-RPC 2.0 stdio Language Server Protocol client with `Content-Length` framing
/// and a non-blocking background reader thread.
pub struct LspStdioClient {
    child: std::process::Child,
    stdin: std::sync::Arc<std::sync::Mutex<std::process::ChildStdin>>,
    rx: std::sync::mpsc::Receiver<LspEvent>,
    pending: std::sync::Arc<std::sync::Mutex<HashMap<u64, PendingLspRequest>>>,
    next_id: u64,
}

impl LspStdioClient {
    pub fn start(bin_path: impl AsRef<Path>, args: &[&str], root_uri: &str) -> Result<Self> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::sync::{mpsc, Arc, Mutex};

        let mut cmd = Command::new(bin_path.as_ref());
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd.spawn().map_err(|e| {
            anyhow!(
                "Failed to spawn LSP server `{}`: {e}",
                bin_path.as_ref().display()
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("LSP server stdin unavailable"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("LSP server stdout unavailable"))?;

        let stdin_arc = Arc::new(Mutex::new(stdin));
        let stdin_bg = Arc::clone(&stdin_arc);
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let pending_bg = Arc::clone(&pending);
        let (tx, rx) = mpsc::channel();

        std::thread::Builder::new()
            .name("nakroth-lsp-reader".into())
            .spawn(move || {
                let mut buf = Vec::with_capacity(8192);
                let mut chunk = [0u8; 4096];
                loop {
                    match stdout.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&chunk[..n]);
                            while let Ok(Some((msg, consumed))) = decode_lsp_message(&buf) {
                                buf.drain(..consumed);
                                dispatch_incoming_lsp_message(&msg, &pending_bg, &stdin_bg, &tx);
                            }
                        }
                    }
                }
            })?;

        let mut client = Self {
            child,
            stdin: stdin_arc,
            rx,
            pending,
            next_id: 1,
        };
        client.send_initialize(root_uri)?;
        Ok(client)
    }

    fn send_initialize(&mut self, root_uri: &str) -> Result<u64> {
        let id = self.alloc_id();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, PendingLspRequest::Initialize);
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": root_uri,
                "capabilities": {
                    "textDocument": {
                        "completion": { "completionItem": { "snippetSupport": false } },
                        "hover": { "contentFormat": ["markdown", "plaintext"] },
                        "publishDiagnostics": {}
                    }
                }
            }
        });
        self.write_message(&payload)?;
        Ok(id)
    }

    pub fn did_open(&mut self, uri: &str, lang_id: &str, text: &str) -> Result<()> {
        let payload = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "languageId": lang_id,
                    "version": 1,
                    "text": text
                }
            }
        });
        self.write_message(&payload)
    }

    pub fn did_change(&mut self, uri: &str, version: i32, text: &str) -> Result<()> {
        let payload = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "version": version
                },
                "contentChanges": [{ "text": text }]
            }
        });
        self.write_message(&payload)
    }

    pub fn request_completion(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        let id = self.alloc_id();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, PendingLspRequest::Completion);
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/completion",
            "params": {
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": col }
            }
        });
        self.write_message(&payload)?;
        Ok(id)
    }

    pub fn request_hover(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        let id = self.alloc_id();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, PendingLspRequest::Hover);
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": col }
            }
        });
        self.write_message(&payload)?;
        Ok(id)
    }

    pub fn request_definition(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        let id = self.alloc_id();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, PendingLspRequest::Definition);
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": col }
            }
        });
        self.write_message(&payload)?;
        Ok(id)
    }

    pub fn poll_events(&self) -> Vec<LspEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn write_message(&self, payload: &Value) -> Result<()> {
        use std::io::Write;
        let frame = encode_lsp_message(payload);
        let mut guard = self
            .stdin
            .lock()
            .map_err(|_| anyhow!("LSP stdin mutex poisoned"))?;
        guard.write_all(&frame)?;
        guard.flush()?;
        Ok(())
    }
}

impl Drop for LspStdioClient {
    fn drop(&mut self) {
        let _ = self.write_message(&json!({
            "jsonrpc": "2.0",
            "method": "exit"
        }));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn dispatch_incoming_lsp_message(
    msg: &Value,
    pending: &std::sync::Mutex<HashMap<u64, PendingLspRequest>>,
    stdin: &std::sync::Mutex<std::process::ChildStdin>,
    tx: &std::sync::mpsc::Sender<LspEvent>,
) {
    if let Some(method) = msg.get("method").and_then(|v| v.as_str()) {
        if method == "textDocument/publishDiagnostics" {
            if let Some(params) = msg.get("params") {
                if let Some((uri, items)) = parse_lsp_diagnostics_notification(params) {
                    let _ = tx.send(LspEvent::Diagnostics { uri, items });
                }
            }
        }
        return;
    }

    if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
        let kind = pending.lock().ok().and_then(|mut m| m.remove(&id));
        let result = msg.get("result").unwrap_or(&Value::Null);
        match kind {
            Some(PendingLspRequest::Initialize) => {
                use std::io::Write;
                let initialized = encode_lsp_message(&json!({
                    "jsonrpc": "2.0",
                    "method": "initialized",
                    "params": {}
                }));
                if let Ok(mut guard) = stdin.lock() {
                    let _ = guard.write_all(&initialized);
                    let _ = guard.flush();
                }
                let _ = tx.send(LspEvent::Initialized);
            }
            Some(PendingLspRequest::Completion) => {
                let labels = parse_lsp_completions_result(result);
                let _ = tx.send(LspEvent::Completions(labels));
            }
            Some(PendingLspRequest::Hover) => {
                if let Some(text) = parse_lsp_hover_result(result) {
                    let _ = tx.send(LspEvent::Hover(text));
                }
            }
            Some(PendingLspRequest::Definition) => {
                if let Some((uri, line, character)) = parse_lsp_definition_result(result) {
                    let _ = tx.send(LspEvent::Definition {
                        uri,
                        line,
                        character,
                    });
                }
            }
            None => {}
        }
    }
}

fn uri_to_pathbuf(uri: &str) -> PathBuf {
    if let Some(rest) = uri.strip_prefix("file:///") {
        let bytes = rest.as_bytes();
        // Windows drive letter URI like `file:///C:/foo/bar.rs`
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return PathBuf::from(rest);
        }
        return PathBuf::from(format!("/{rest}"));
    }
    PathBuf::from(uri)
}

/// Parses a `textDocument/publishDiagnostics` `params` JSON object into `(uri, Vec<LspDiagnostic>)`.
pub fn parse_lsp_diagnostics_notification(params: &Value) -> Option<(String, Vec<LspDiagnostic>)> {
    let uri = params.get("uri")?.as_str()?.to_string();
    let file = uri_to_pathbuf(&uri);
    let diag_arr = params.get("diagnostics")?.as_array()?;
    let mut items = Vec::with_capacity(diag_arr.len());

    for d in diag_arr {
        let message = d
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let severity = match d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) {
            1 => DiagnosticSeverity::Error,
            2 => DiagnosticSeverity::Warning,
            3 => DiagnosticSeverity::Information,
            _ => DiagnosticSeverity::Hint,
        };
        let range_val = d.get("range");
        let start_line = range_val
            .and_then(|r| r.get("start"))
            .and_then(|p| p.get("line"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let start_char = range_val
            .and_then(|r| r.get("start"))
            .and_then(|p| p.get("character"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let end_line = range_val
            .and_then(|r| r.get("end"))
            .and_then(|p| p.get("line"))
            .and_then(|v| v.as_u64())
            .unwrap_or(start_line as u64) as u32;
        let end_char = range_val
            .and_then(|r| r.get("end"))
            .and_then(|p| p.get("character"))
            .and_then(|v| v.as_u64())
            .unwrap_or(start_char as u64) as u32;
        let code = d.get("code").and_then(|c| {
            c.as_str()
                .map(|s| s.to_string())
                .or_else(|| c.as_i64().map(|n| n.to_string()))
        });
        let source = d
            .get("source")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        items.push(LspDiagnostic {
            file: file.clone(),
            range: LspRange {
                start: LspPosition {
                    line: start_line,
                    character: start_char,
                },
                end: LspPosition {
                    line: end_line,
                    character: end_char,
                },
            },
            severity,
            code,
            source,
            message,
        });
    }

    Some((uri, items))
}

/// Extracts completion item labels from an LSP `textDocument/completion` response result.
pub fn parse_lsp_completions_result(result: &Value) -> Vec<String> {
    let arr = result
        .as_array()
        .or_else(|| result.get("items").and_then(|v| v.as_array()));
    let Some(items) = arr else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.get("label").and_then(|v| v.as_str()).map(str::to_string))
        .collect()
}

/// Extracts hover text from an LSP `textDocument/hover` response result.
pub fn parse_lsp_hover_result(result: &Value) -> Option<String> {
    let contents = result.get("contents")?;
    if let Some(s) = contents.as_str() {
        return Some(s.to_string());
    }
    if let Some(val) = contents.get("value").and_then(|v| v.as_str()) {
        return Some(val.to_string());
    }
    if let Some(arr) = contents.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|entry| {
                entry
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| entry.get("value").and_then(|v| v.as_str()).map(str::to_string))
            })
            .collect();
        if !parts.is_empty() {
            return Some(parts.join("\n"));
        }
    }
    None
}

/// Extracts `(uri, line, character)` from a `textDocument/definition` Location or Location[] result.
pub fn parse_lsp_definition_result(result: &Value) -> Option<(String, u32, u32)> {
    let loc = if let Some(arr) = result.as_array() {
        arr.first()?
    } else {
        result
    };
    let uri = loc
        .get("uri")
        .or_else(|| loc.get("targetUri"))
        .and_then(|v| v.as_str())?
        .to_string();
    let range = loc
        .get("range")
        .or_else(|| loc.get("targetSelectionRange"))
        .or_else(|| loc.get("targetRange"))?;
    let line = range.get("start")?.get("line")?.as_u64()? as u32;
    let character = range.get("start")?.get("character")?.as_u64()? as u32;
    Some((uri, line, character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_content_length_framing_handles_partial_and_concatenated_frames() {
        let msg1 = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let msg2 = json!({"jsonrpc": "2.0", "method": "initialized", "params": {}});
        let mut wire = encode_lsp_message(&msg1);
        let second = encode_lsp_message(&msg2);
        wire.extend_from_slice(&second);

        // Partial frame returns Ok(None)
        assert!(decode_lsp_message(&wire[..10]).unwrap().is_none());

        let (decoded1, consumed1) = decode_lsp_message(&wire).unwrap().unwrap();
        assert_eq!(decoded1, msg1);
        let (decoded2, consumed2) = decode_lsp_message(&wire[consumed1..]).unwrap().unwrap();
        assert_eq!(decoded2, msg2);
        assert_eq!(consumed1 + consumed2, wire.len());

        // Missing Content-Length header returns Err
        assert!(decode_lsp_message(b"X-Other: 1\r\n\r\n{}").is_err());
    }

    #[test]
    fn parses_publish_diagnostics_completions_and_hover_payloads() {
        let diag_params = json!({
            "uri": "file:///D:/Nakroth/App/src/main.rs",
            "diagnostics": [
                {
                    "range": {
                        "start": { "line": 10, "character": 4 },
                        "end": { "line": 10, "character": 12 }
                    },
                    "severity": 1,
                    "code": "E0425",
                    "source": "rustc",
                    "message": "cannot find value `foo` in this scope"
                },
                {
                    "range": {
                        "start": { "line": 2, "character": 0 },
                        "end": { "line": 2, "character": 5 }
                    },
                    "severity": 2,
                    "code": 101,
                    "source": "rust-analyzer",
                    "message": "unused variable"
                }
            ]
        });

        let (uri, items) = parse_lsp_diagnostics_notification(&diag_params).unwrap();
        assert_eq!(uri, "file:///D:/Nakroth/App/src/main.rs");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].severity, DiagnosticSeverity::Error);
        assert_eq!(items[0].range.start.line, 10);
        assert_eq!(items[0].range.start.character, 4);
        assert_eq!(items[0].code.as_deref(), Some("E0425"));
        assert_eq!(items[0].source.as_deref(), Some("rustc"));
        assert_eq!(items[1].severity, DiagnosticSeverity::Warning);
        assert_eq!(items[1].code.as_deref(), Some("101"));

        let comp_list = json!({
            "isIncomplete": false,
            "items": [
                { "label": "println!" },
                { "label": "eprintln!" }
            ]
        });
        assert_eq!(
            parse_lsp_completions_result(&comp_list),
            vec!["println!".to_string(), "eprintln!".to_string()]
        );

        let hover_res = json!({
            "contents": { "kind": "markdown", "value": "```rust\nfn main()\n```" }
        });
        assert_eq!(
            parse_lsp_hover_result(&hover_res).as_deref(),
            Some("```rust\nfn main()\n```")
        );
    }
}
