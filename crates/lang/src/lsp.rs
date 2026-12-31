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
        if buf.len() > 8192 { return Err(anyhow!("oversized LSP header")); }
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
    if len > 64 * 1024 * 1024 { return Err(anyhow!("oversized LSP message")); }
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
            update_cmd: "rustup update",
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
    InitializeFailed,
    Disconnected,
    Diagnostics {
        uri: String,
        items: Vec<LspDiagnostic>,
    },
    Completions { origin_uri: String, items: Vec<LspCompletion> },
    DefinitionUnavailable { origin_uri: String },
    Hover { origin_uri: String, text: String },
    Definition {
        origin_uri: String,
        uri: String,
        line: u32,
        character: u32,
    },
}

struct PendingLspRequest {
    method: &'static str,
    uri: String,
    caret: Option<(u32, u32)>,
    sent: Instant,
}

struct Document {
    version: i32,
    buffer_version: Option<u64>,
    diagnostics_due: Option<Instant>,
}

pub struct LspStdioClient {
    binary: String,
    child: std::process::Child,
    writer: std::sync::mpsc::SyncSender<Value>,
    rx: std::sync::mpsc::Receiver<Value>,
    pending: HashMap<u64, PendingLspRequest>,
    next_id: u64,
    documents: HashMap<String, Document>,
    last_version: i32,
    diagnostic_provider: Option<Value>,
    last_close: Instant,
    before_initialize: Option<Vec<Value>>,
    started: Instant,
    failed: bool,
}

impl LspStdioClient {
    pub fn has_document(&self, uri: &str) -> bool { self.documents.contains_key(uri) }
    pub fn process_id(&self) -> u32 { self.child.id() }
    pub fn binary_name(&self) -> &str { &self.binary }
    pub fn has_pending_request(&self) -> bool { self.before_initialize.is_some() || !self.pending.is_empty() }
    pub fn document_count(&self) -> usize { self.documents.len() }
    pub fn idle_for(&self, duration: Duration) -> bool {
        self.documents.is_empty() && !self.has_pending_request() && self.last_close.elapsed() >= duration
    }

    pub fn start(bin_path: impl AsRef<Path>, args: &[&str], root_uri: &str) -> Result<Self> {
        use std::io::{Read, Write};
        use std::process::{Command, Stdio};
        use std::sync::mpsc;
        let mut cmd = Command::new(bin_path.as_ref());
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let child = cmd.spawn().map_err(|e| anyhow!("failed to start {}: {e}", bin_path.as_ref().display()))?;
        let (writer, outgoing) = mpsc::sync_channel(256);
        let (incoming, rx) = mpsc::sync_channel(128);
        let mut client = Self {
            binary: bin_path.as_ref().file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            child, writer, rx, pending: HashMap::new(), next_id: 2,
            documents: HashMap::new(), last_version: 0, diagnostic_provider: None, last_close: Instant::now(),
            before_initialize: Some(Vec::new()), started: Instant::now(), failed: false,
        };
        let mut stdin = client.child.stdin.take().ok_or_else(|| anyhow!("LSP stdin unavailable"))?;
        let mut stdout = client.child.stdout.take().ok_or_else(|| anyhow!("LSP stdout unavailable"))?;
        std::thread::Builder::new().name("nakroth-lsp-writer".into()).spawn(move || {
            for message in outgoing {
                if stdin.write_all(&encode_lsp_message(&message)).and_then(|_| stdin.flush()).is_err() { break; }
            }
        })?;
        std::thread::Builder::new().name("nakroth-lsp-reader".into()).spawn(move || {
            let mut buf = Vec::with_capacity(8192);
            let mut chunk = [0u8; 8192];
            while let Ok(n) = stdout.read(&mut chunk) {
                if n == 0 { break; }
                buf.extend_from_slice(&chunk[..n]);
                loop {
                    match decode_lsp_message(&buf) {
                        Ok(Some((msg, consumed))) => {
                            buf.drain(..consumed);
                            if incoming.send(msg).is_err() { return; }
                        }
                        Ok(None) => break,
                        Err(_) => return,
                    }
                }
            }
        })?;
        let mut params = json!({
            "processId": std::process::id(), "rootUri": root_uri,
            "workspaceFolders": [{"uri": root_uri, "name": "workspace"}],
            "capabilities": {
                "workspace": {"configuration": true, "diagnostics": {"refreshSupport": true}},
                "textDocument": {
                    "completion": {"completionItem": {"snippetSupport": false}},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "definition": {"linkSupport": true},
                    "diagnostic": {"dynamicRegistration": false},
                    "publishDiagnostics": {"versionSupport": true}
                }
            }
        });
        if client.binary.eq_ignore_ascii_case("tsrs") {
            params["initializationOptions"] = json!({"enableTelemetry":false, "runExternalCode":false});
        }
        client.send(json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":params}))?;
        Ok(client)
    }

    fn send(&mut self, message: Value) -> Result<()> {
        self.writer.try_send(message).map_err(|e| {
            self.failed = true;
            anyhow!("language server writer unavailable: {e}")
        })
    }

    fn send_when_ready(&mut self, message: Value) -> Result<()> {
        if let Some(queue) = &mut self.before_initialize {
            if queue.len() >= 255 {
                self.failed = true;
                return Err(anyhow!("language server initialization queue is full"));
            }
            queue.push(message);
            Ok(())
        } else {
            self.send(message)
        }
    }

    pub fn did_open(&mut self, uri: &str, lang_id: &str, text: &str) -> Result<()> {
        if self.has_document(uri) { return Ok(()); }
        let version = self.last_version.saturating_add(1);
        self.send_when_ready(json!({"jsonrpc":"2.0", "method":"textDocument/didOpen", "params":{
            "textDocument":{"uri":uri, "languageId":lang_id, "version":version, "text":text}
        }}))?;
        self.last_version = version;
        self.documents.insert(uri.to_owned(), Document {
            version, buffer_version: None, diagnostics_due: Some(Instant::now() + Duration::from_millis(100)),
        });
        Ok(())
    }

    pub fn did_change(&mut self, uri: &str, version: i32, text: &str) -> Result<()> {
        let doc = self.documents.get(uri).ok_or_else(|| anyhow!("document not open"))?;
        if version <= doc.version { return Err(anyhow!("stale document change")); }
        self.pending.retain(|_, req| req.uri != uri);
        if let Some(queue) = &mut self.before_initialize {
            queue.retain(|m| m["params"]["textDocument"]["uri"] != uri || m["method"] == "textDocument/didOpen");
        }
        self.send_when_ready(json!({"jsonrpc":"2.0", "method":"textDocument/didChange", "params":{
            "textDocument":{"uri":uri, "version":version}, "contentChanges":[{"text":text}]
        }}))?;
        self.last_version = self.last_version.max(version);
        if let Some(doc) = self.documents.get_mut(uri) {
            doc.version = version;
            doc.diagnostics_due = Some(Instant::now() + Duration::from_millis(150));
        }
        Ok(())
    }

    pub fn sync_document(&mut self, uri: &str, language: &str, revision: u64, text: impl FnOnce() -> String) -> Result<()> {
        if let Some(doc) = self.documents.get(uri) {
            if doc.buffer_version == Some(revision) { return Ok(()); }
            self.did_change(uri, self.last_version.saturating_add(1), &text())?;
        } else {
            self.did_open(uri, language, &text())?;
        }
        if let Some(doc) = self.documents.get_mut(uri) { doc.buffer_version = Some(revision); }
        Ok(())
    }

    pub fn did_close(&mut self, uri: &str) -> Result<()> {
        if self.documents.remove(uri).is_none() { return Ok(()); }
        self.last_close = Instant::now();
        self.pending.retain(|_, req| req.uri != uri);
        if let Some(queue) = &mut self.before_initialize {
            queue.retain(|m| m["params"]["textDocument"]["uri"] != uri);
            return Ok(());
        }
        self.send(json!({"jsonrpc":"2.0", "method":"textDocument/didClose", "params":{"textDocument":{"uri":uri}}}))
    }

    pub fn request_completion(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        self.request("textDocument/completion", uri, line, col, true)
    }

    pub fn request_hover(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        self.request("textDocument/hover", uri, line, col, true)
    }

    pub fn request_mouse_hover(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        self.request("textDocument/hover", uri, line, col, false)
    }

    pub fn request_definition(&mut self, uri: &str, line: u32, col: u32) -> Result<u64> {
        self.request("textDocument/definition", uri, line, col, true)
    }

    fn request(&mut self, method: &'static str, uri: &str, line: u32, col: u32, track_caret: bool) -> Result<u64> {
        if !self.has_document(uri) { return Err(anyhow!("document not open")); }
        self.pending.retain(|_, r| r.method != method || r.uri != uri);
        let id = self.next_id;
        self.next_id += 1;
        if let Some(queue) = &mut self.before_initialize {
            queue.retain(|m| m["id"].as_u64().is_none_or(|id| self.pending.contains_key(&id)));
        }
        self.send_when_ready(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":{
            "textDocument":{"uri":uri}, "position":{"line":line, "character":col}
        }}))?;
        self.pending.insert(id, PendingLspRequest {
            method, uri: uri.to_owned(), caret: track_caret.then_some((line, col)), sent: Instant::now(),
        });
        Ok(id)
    }

    pub fn retain_current_requests(&mut self, active: Option<(&str, (u32, u32))>) {
        self.pending.retain(|_, r| r.method == "textDocument/diagnostic" || active.is_some_and(|(uri, caret)| {
            r.uri == uri && r.caret.is_none_or(|point| point == caret)
        }));
    }

    fn pull_diagnostics(&mut self) -> Result<()> {
        let Some(provider) = &self.diagnostic_provider else { return Ok(()) };
        let identifier = provider["identifier"].as_str().map(str::to_owned);
        let now = Instant::now();
        let due: Vec<_> = self.documents.iter_mut().filter_map(|(uri, doc)| {
            (doc.diagnostics_due? <= now).then(|| {
                doc.diagnostics_due = None;
                uri.clone()
            })
        }).take(8).collect();
        for uri in due {
            let id = self.next_id;
            self.next_id += 1;
            let mut params = json!({"textDocument":{"uri":uri}});
            if let Some(name) = &identifier { params["identifier"] = json!(name); }
            let method = "textDocument/diagnostic";
            self.pending.retain(|_, request| request.method != method || request.uri != uri);
            self.send(json!({"jsonrpc":"2.0", "method":method, "id":id, "params":params}))?;
            self.pending.insert(id, PendingLspRequest { method, uri, caret: None, sent: now });
        }
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<LspEvent> {
        use std::sync::mpsc::TryRecvError;
        let mut events = Vec::new();
        if self.pull_diagnostics().is_err() { self.failed = true; }
        self.pending.retain(|_, r| r.sent.elapsed() < Duration::from_secs(30));
        if self.before_initialize.is_some() && self.started.elapsed() > Duration::from_secs(30) {
            self.failed = true;
        }
        for _ in 0..128 {
            if self.failed { break; }
            match self.rx.try_recv() {
                Ok(msg) => match self.receive(msg) {
                    Ok(Some(event)) => events.push(event),
                    Ok(None) => {}
                    Err(_) => self.failed = true,
                },
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.failed = true,
            }
        }
        if self.failed {
            events.push(if self.before_initialize.is_some() { LspEvent::InitializeFailed } else { LspEvent::Disconnected });
        }
        events
    }

    fn receive(&mut self, msg: Value) -> Result<Option<LspEvent>> {
        if let Some(method) = msg["method"].as_str() {
            let params = &msg["params"];
            if let Some(id) = msg.get("id") {
                let result = match method {
                    "workspace/configuration" => json!(vec![Value::Null; params["items"].as_array().map_or(0, Vec::len)]),
                    "window/workDoneProgress/create" | "client/registerCapability" | "client/unregisterCapability"
                    | "window/showMessageRequest" => Value::Null,
                    "workspace/diagnostic/refresh" => {
                        for doc in self.documents.values_mut() { doc.diagnostics_due = Some(Instant::now()); }
                        Value::Null
                    }
                    _ => {
                        self.send(json!({"jsonrpc":"2.0", "id":id, "error":{"code":-32601, "message":"Method not found"}}))?;
                        return Ok(None);
                    }
                };
                self.send(json!({"jsonrpc":"2.0", "id":id, "result":result}))?;
            } else if method == "textDocument/publishDiagnostics" {
                let Some(raw) = params["uri"].as_str() else { return Ok(None) };
                let Some(path) = uri_to_pathbuf(raw) else { return Ok(None) };
                let uri = file_uri(&path);
                let Some(doc) = self.documents.get(&uri) else { return Ok(None) };
                if params["version"].as_i64().is_some_and(|v| v != i64::from(doc.version)) { return Ok(None); }
                return Ok(parse_lsp_diagnostics_notification(params).map(|(_, items)| LspEvent::Diagnostics { uri, items }));
            }
            return Ok(None);
        }
        let Some(id) = msg["id"].as_u64() else { return Ok(None) };
        let result = &msg["result"];
        if id == 1 && self.before_initialize.is_some() {
            if !result["capabilities"].is_object() { return Err(anyhow!("initialize failed")); }
            if result["capabilities"]["diagnosticProvider"].is_object() {
                self.diagnostic_provider = Some(result["capabilities"]["diagnosticProvider"].clone());
            }
            self.send(json!({"jsonrpc":"2.0", "method":"initialized", "params":{}}))?;
            for message in self.before_initialize.take().unwrap_or_default() {
                if message["id"].as_u64().is_none_or(|id| self.pending.contains_key(&id)) { self.send(message)?; }
            }
            return Ok(Some(LspEvent::Initialized));
        }
        let Some(req) = self.pending.remove(&id) else { return Ok(None) };
        let origin_uri = req.uri;
        Ok(match req.method {
            "textDocument/diagnostic" if result["kind"] == "full" => {
                let params = json!({"uri":origin_uri, "diagnostics":result["items"]});
                parse_lsp_diagnostics_notification(&params).map(|(uri, items)| LspEvent::Diagnostics { uri, items })
            }
            "textDocument/completion" => Some(LspEvent::Completions { origin_uri, items: completion_items(result) }),
            "textDocument/hover" => parse_lsp_hover_result(result).map(|text| LspEvent::Hover { origin_uri, text }),
            "textDocument/definition" => Some(match parse_lsp_definition_result(result) {
                Some((uri, line, character)) => LspEvent::Definition { origin_uri, uri, line, character },
                None => LspEvent::DefinitionUnavailable { origin_uri },
            }),
            _ => None,
        })
    }
}

impl Drop for LspStdioClient {
    fn drop(&mut self) { self.shutdown(); }
}

impl LspStdioClient {
    fn shutdown(&mut self) {
        if let Ok(Some(_)) = self.child.try_wait() { return; }
        if self.before_initialize.is_none() && !self.failed {
            let id = self.next_id;
            if self.send(json!({"jsonrpc":"2.0", "id":id, "method":"shutdown"})).is_ok() {
                let deadline = Instant::now() + Duration::from_millis(500);
                while Instant::now() < deadline {
                    let Ok(msg) = self.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) else { break };
                    if msg["id"] == id && msg.get("method").is_none() {
                        let _ = self.send(json!({"jsonrpc":"2.0", "method":"exit"}));
                        while Instant::now() < deadline {
                            if let Ok(Some(_)) = self.child.try_wait() { return; }
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        break;
                    }
                }
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn file_uri(path: &Path) -> String {
    url::Url::from_file_path(path).map(String::from).unwrap_or_default()
}

pub fn uri_to_pathbuf(uri: &str) -> Option<PathBuf> {
    url::Url::parse(uri).ok()?.to_file_path().ok()
}

/// Parses a `textDocument/publishDiagnostics` `params` JSON object into `(uri, Vec<LspDiagnostic>)`.
pub fn parse_lsp_diagnostics_notification(params: &Value) -> Option<(String, Vec<LspDiagnostic>)> {
    let uri = params.get("uri")?.as_str()?.to_string();
    let file = uri_to_pathbuf(&uri)?;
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspTextEdit {
    pub range: LspRange,
    pub new_text: String,
}

#[derive(Debug, Clone)]
pub struct LspCompletion {
    pub label: String,
    pub insert_text: String,
    pub range: Option<LspRange>,
    pub additional_edits: Vec<LspTextEdit>,
    pub detail: String,
    pub documentation: String,
}

fn completion_items(result: &Value) -> Vec<LspCompletion> {
    let Some(items) = result.as_array().or_else(|| result["items"].as_array()) else { return Vec::new() };
    items.iter().filter_map(|item| {
        let label = item["label"].as_str()?;
        let edit = &item["textEdit"];
        let range = edit.get("range").or_else(|| edit.get("replace"))
            .map(|range| serde_json::from_value(range.clone())).transpose().ok()?;
        let insert_text = edit["newText"].as_str().or_else(|| item["insertText"].as_str()).unwrap_or(label);
        let additional_edits = item.get("additionalTextEdits")
            .map(|edits| serde_json::from_value(edits.clone())).transpose().ok()?.unwrap_or_default();
        let docs = &item["documentation"];
        Some(LspCompletion {
            label: label.to_owned(), insert_text: insert_text.to_owned(), range, additional_edits,
            detail: item["detail"].as_str().unwrap_or("LSP").to_owned(),
            documentation: docs.as_str().or_else(|| docs["value"].as_str()).unwrap_or_default().to_owned(),
        })
    }).take(40).collect()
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
    fn stdio_keeps_live_buffers_and_rejects_stale_replies() {
        let fixture = r#"
const assert = require('node:assert/strict');
let bytes = Buffer.alloc(0), ready = false, open, completion, changed = false, closed = false, stopped = false;
function send(payload) {
    const body = JSON.stringify({jsonrpc: '2.0', ...payload});
    process.stdout.write('Content-Length: ' + Buffer.byteLength(body) + '\r\n\r\n' + body);
}
function receive({id, method, params, result}) {
    if (method === 'initialize') {
        assert.equal(params.capabilities.textDocument.diagnostic.dynamicRegistration, false);
        send({id, result: {capabilities: {textDocumentSync: 1, diagnosticProvider: {identifier: 'fixture'}}}});
        return;
    }
    if (method === 'initialized') { ready = true; return; }
    assert(ready);
    if (method === 'textDocument/didOpen') open = params.textDocument;
    if (method === 'textDocument/completion') completion = id;
    if (method === 'textDocument/didChange') {
        assert.equal(open.text, 'unsaved');
        assert.equal(params.contentChanges[0].text, 'new text');
        changed = true;
        send({id: completion, result: [{label: 'obsolete'}]});
        for (const version of [1, 2]) send({method: 'textDocument/publishDiagnostics',
            params: {uri: open.uri, version, diagnostics: [{message: String(version)}]}});
        send({id: 'cfg', method: 'workspace/configuration', params: {items: [{}, {}]}});
    }
    if (id === 'cfg') {
        assert.deepEqual(result, [null, null]);
        send({method: 'textDocument/publishDiagnostics', params: {uri: open.uri, version: 2, diagnostics: []}});
    }
    if (method === 'textDocument/hover') send({id, result: {contents: 'new text'}});
    if (method === 'textDocument/definition') send({id, result: [{targetUri: open.uri,
        targetSelectionRange: {start: {line: 2, character: 3}}}]});
    if (method === 'textDocument/diagnostic') {
        assert.equal(params.identifier, 'fixture');
        send({id, result: {kind: 'full', items: [{message: changed ? 'pull' : 'obsolete'}]}});
    }
    if (method === 'textDocument/didClose') closed = true;
    if (method === 'shutdown') { assert(closed); stopped = true; send({id, result: null}); }
    if (method === 'exit') process.exit(stopped ? 0 : 1);
}
process.stdin.on('data', chunk => {
    bytes = Buffer.concat([bytes, chunk]);
    while (true) {
        const end = bytes.indexOf('\r\n\r\n');
        if (end < 0) return;
        const size = +bytes.subarray(0, end).toString().split(':')[1];
        if (bytes.length < end + 4 + size) return;
        receive(JSON.parse(bytes.subarray(end + 4, end + 4 + size)));
        bytes = bytes.subarray(end + 4 + size);
    }
});
"#;
        let uri = "file:///D:/fixture/untitled.ts";
        let mut client = LspStdioClient::start("node", &["-e", fixture], "file:///D:/fixture").unwrap();
        client.did_open(uri, "typescript", "unsaved").unwrap();
        let start = Instant::now();
        let mut pulled = false;
        let (mut ready, mut hover, mut definition, mut diagnostic, mut cleared) = (false, false, false, false, false);
        while start.elapsed() < Duration::from_secs(15) {
            for event in client.poll_events() {
                match event {
                    LspEvent::Initialized => {
                        ready = true;
                        client.request_completion(uri, 0, 1).unwrap();
                        client.did_change(uri, 2, "new text").unwrap();
                        client.request_hover(uri, 0, 3).unwrap();
                        client.request_definition(uri, 0, 3).unwrap();
                    }
                    LspEvent::Diagnostics { items, .. } if items.is_empty() => cleared = true,
                    LspEvent::Diagnostics { items, .. } if items[0].message == "pull" => pulled = true,
                    LspEvent::Diagnostics { items, .. } => {
                        assert_eq!(items[0].message, "2", "stale diagnostics reached the editor");
                        diagnostic = true;
                    }
                    LspEvent::Hover { text, .. } => hover = text == "new text",
                    LspEvent::Definition { line: 2, character: 3, .. } => definition = true,
                    other => panic!("unexpected or stale event: {other:?}"),
                }
            }
            if ready && hover && definition && diagnostic && cleared && pulled { break; }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(ready && hover && definition && diagnostic && cleared && pulled);
        client.did_close(uri).unwrap();
        assert!(!client.has_document(uri));
        client.shutdown();
        assert!(client.child.wait().unwrap().success(), "didClose, shutdown and exit must be ordered");
    }

    #[test]
    fn completion_replacements_keep_utf16_ranges_and_import_edits() {
        let range = json!({"start":{"line":2,"character":3}, "end":{"line":2,"character":5}});
        let items = completion_items(&json!({"items":[
            {"label":"example()", "insertText":"fallback", "textEdit":{"range":range, "newText":"example"},
             "additionalTextEdits":[{"range":range,"newText":"import"}]},
            {"label":"abc", "insertText":"abc()"}
        ]}));
        assert_eq!(items[0].insert_text, "example");
        assert_eq!(items[0].range.as_ref().unwrap().start.character, 3);
        assert_eq!(items[0].additional_edits[0].new_text, "import");
        assert_eq!(items[1].insert_text, "abc()");
    }

    #[test]
    fn file_uris_escape_reserved_characters_and_roundtrip() {
        let path = if cfg!(windows) { Path::new(r"D:\fixture\a #100%.rs") } else { Path::new("/fixture/a #100%.rs") };
        let uri = file_uri(path);
        assert!(uri.ends_with("/a%20%23100%25.rs"));
        assert_eq!(uri_to_pathbuf(&uri).as_deref(), Some(path));
        assert!(uri_to_pathbuf("https://invalid.example/test").is_none());
    }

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
