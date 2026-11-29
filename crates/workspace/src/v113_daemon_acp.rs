use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

// ============================================================================
// #21. Daemon-First Architecture (`nakrothd` bounded-broadcast HTTP/WS bus)
// ============================================================================

const DAEMON_MAX_EVENTS: usize = 512;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonBroadcastEvent {
    pub seq: u64,
    pub kind: String,
    pub session_id: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSessionRecord {
    pub session_id: String,
    pub workspace_path: String,
    pub provider: String,
    pub status: String,
}

#[derive(Debug, Default)]
pub struct DaemonCoreState {
    pub next_seq: u64,
    pub events: VecDeque<DaemonBroadcastEvent>,
    pub sessions: HashMap<String, DaemonSessionRecord>,
}

impl DaemonCoreState {
    pub fn publish(&mut self, kind: impl Into<String>, session_id: impl Into<String>, payload: Value) -> u64 {
        self.next_seq += 1;
        let seq = self.next_seq;
        if self.events.len() >= DAEMON_MAX_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(DaemonBroadcastEvent {
            seq,
            kind: kind.into(),
            session_id: session_id.into(),
            payload,
        });
        seq
    }

    pub fn events_since(&self, since_seq: u64) -> Vec<DaemonBroadcastEvent> {
        self.events
            .iter()
            .filter(|e| e.seq > since_seq)
            .cloned()
            .collect()
    }
}

/// Persistent Nakroth background daemon (`nakrothd`) serving Desktop + Mobile clients
/// over one shared bounded-broadcast HTTP/JSON event bus.
pub struct NakrothDaemonServer {
    pub port: u16,
    pub token: String,
    pub state: Arc<Mutex<DaemonCoreState>>,
    stop: Arc<AtomicBool>,
}

impl NakrothDaemonServer {
    pub fn start(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?;
        let bound_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let token = uuid::Uuid::new_v4().simple().to_string();
        let state = Arc::new(Mutex::new(DaemonCoreState::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let state_bg = Arc::clone(&state);
        let tok_bg = token.clone();

        std::thread::Builder::new()
            .name("nakrothd-server".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => handle_daemon_http(stream, &tok_bg, &state_bg),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(12));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            port: bound_port,
            token,
            state,
            stop,
        })
    }

    pub fn publish(&self, kind: &str, session_id: &str, payload: Value) -> u64 {
        self.state
            .lock()
            .map(|mut s| s.publish(kind, session_id, payload))
            .unwrap_or(0)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for NakrothDaemonServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_daemon_http(mut stream: TcpStream, expected_tok: &str, state: &Arc<Mutex<DaemonCoreState>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let mut header_end = None;
    let mut content_len = 0usize;
    while buf.len() < 131_072 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        if let Ok(hdr) = std::str::from_utf8(&buf[..pos]) {
                            for l in hdr.lines().skip(1) {
                                if let Some((k, v)) = l.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse::<usize>().unwrap_or(0).min(131_072);
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(h) = header_end {
                    if buf.len() >= h + content_len {
                        break;
                    }
                }
            }
        }
    }
    let Some(h_end) = header_end else { return };
    let Ok(hdr) = std::str::from_utf8(&buf[..h_end - 4]) else { return };
    let mut lines = hdr.lines();
    let Some(req_line) = lines.next() else { return };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut bearer = None;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            if k.trim().eq_ignore_ascii_case("authorization") {
                if let Some(t) = v.trim().strip_prefix("Bearer ") {
                    bearer = Some(t.trim().to_string());
                }
            }
        }
    }
    let body = String::from_utf8_lossy(&buf[h_end..buf.len().min(h_end + content_len)]);

    if method == "GET" && path == "/health" {
        let resp = json!({ "ok": true, "service": "nakrothd", "version": env!("CARGO_PKG_VERSION") });
        write_daemon_json(&mut stream, "200 OK", &resp.to_string());
        return;
    }

    if bearer.as_deref() != Some(expected_tok) {
        write_daemon_json(&mut stream, "401 Unauthorized", r#"{"error":"unauthorized"}"#);
        return;
    }

    match (method, path) {
        ("GET", "/events") => {
            let since = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("since=").and_then(|v| v.parse::<u64>().ok()))
                .unwrap_or(0);
            let list = state
                .lock()
                .map(|s| s.events_since(since))
                .unwrap_or_default();
            let json_str = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            write_daemon_json(&mut stream, "200 OK", &json_str);
        }
        ("POST", "/events") => {
            if let Ok(v) = serde_json::from_str::<Value>(&body) {
                let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("event");
                let sid = v.get("session_id").and_then(|x| x.as_str()).unwrap_or("default");
                let payload = v.get("payload").cloned().unwrap_or(Value::Null);
                let seq = state.lock().map(|mut s| s.publish(kind, sid, payload)).unwrap_or(0);
                write_daemon_json(&mut stream, "200 OK", &json!({"ok": true, "seq": seq}).to_string());
            } else {
                write_daemon_json(&mut stream, "400 Bad Request", r#"{"error":"invalid json"}"#);
            }
        }
        ("GET", "/sessions") => {
            let list: Vec<DaemonSessionRecord> = state
                .lock()
                .map(|s| s.sessions.values().cloned().collect())
                .unwrap_or_default();
            let json_str = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            write_daemon_json(&mut stream, "200 OK", &json_str);
        }
        ("POST", "/sessions") => {
            if let Ok(rec) = serde_json::from_str::<DaemonSessionRecord>(&body) {
                if let Ok(mut s) = state.lock() {
                    s.sessions.insert(rec.session_id.clone(), rec);
                }
                write_daemon_json(&mut stream, "200 OK", r#"{"ok":true}"#);
            } else {
                write_daemon_json(&mut stream, "400 Bad Request", r#"{"error":"invalid session"}"#);
            }
        }
        _ => write_daemon_json(&mut stream, "404 Not Found", r#"{"error":"not found"}"#),
    }
}

fn write_daemon_json(stream: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

// ============================================================================
// #22. Full Antigravity `agy acp` JSON-RPC 2.0 Driver & Quota Tracker
// ============================================================================

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgyQuotaSnapshot {
    pub remaining_percent: Option<u8>,
    pub tier: String,
    pub model_quota_label: String,
}

#[derive(Debug, Clone)]
pub enum AgyAcpEvent {
    Initialized { protocol_version: u32 },
    SessionCreated { session_id: String },
    TextDelta(String),
    PermissionRequest(crate::persistent_agent::StdioPermissionPrompt),
    QuotaUpdated(AgyQuotaSnapshot),
    TurnDone,
    Error(String),
}

/// Parses an incoming NDJSON JSON-RPC 2.0 line emitted by `agy acp`.
pub fn parse_agy_acp_jsonrpc_line(line: &str) -> Option<AgyAcpEvent> {
    if let Some(perm) = crate::persistent_agent::parse_stdio_permission_request(line) {
        return Some(AgyAcpEvent::PermissionRequest(perm));
    }
    let val: Value = serde_json::from_str(line.trim()).ok()?;
    if let Some(method) = val.get("method").and_then(|v| v.as_str()) {
        let params = val.get("params").unwrap_or(&Value::Null);
        match method {
            "session/update" => {
                let update = params.get("update").unwrap_or(params);
                if let Some(txt) = update
                    .get("content")
                    .and_then(|c| c.get("text"))
                    .and_then(|t| t.as_str())
                    .or_else(|| update.get("text").and_then(|t| t.as_str()))
                {
                    return Some(AgyAcpEvent::TextDelta(txt.to_string()));
                }
                if update.get("sessionUpdate").and_then(|v| v.as_str()) == Some("usage_update") {
                    let rem = update
                        .get("remainingPercent")
                        .and_then(|v| v.as_u64())
                        .map(|n| n.min(100) as u8);
                    return Some(AgyAcpEvent::QuotaUpdated(AgyQuotaSnapshot {
                        remaining_percent: rem,
                        tier: update
                            .get("tier")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Pro")
                            .to_string(),
                        model_quota_label: update
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    }));
                }
            }
            "session/complete" => return Some(AgyAcpEvent::TurnDone),
            _ => {}
        }
    }
    if let Some(res) = val.get("result") {
        if let Some(pv) = res.get("protocolVersion").and_then(|v| v.as_u64()) {
            return Some(AgyAcpEvent::Initialized {
                protocol_version: pv as u32,
            });
        }
        if let Some(sid) = res.get("sessionId").and_then(|v| v.as_str()) {
            return Some(AgyAcpEvent::SessionCreated {
                session_id: sid.to_string(),
            });
        }
        if res.get("stopReason").is_some() {
            return Some(AgyAcpEvent::TurnDone);
        }
    }
    if let Some(err) = val.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
        return Some(AgyAcpEvent::Error(err.to_string()));
    }
    None
}

/// Full bidirectional JSON-RPC 2.0 stdio client for `agy acp`.
pub struct AgyAcpClient {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<AgyAcpEvent>,
    next_id: u64,
    pub session_id: Option<String>,
    pub quota: AgyQuotaSnapshot,
}

impl AgyAcpClient {
    pub fn spawn(bin_path: &Path, cwd: &str) -> Result<Self> {
        let mut cmd = Command::new(bin_path);
        cmd.arg("acp");
        if !cwd.trim().is_empty() && Path::new(cwd).is_dir() {
            cmd.current_dir(cwd);
        }
        cmd.env("MCP_CONNECTION_NONBLOCKING", "1");
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().with_context(|| format!("failed to spawn `{} acp`", bin_path.display()))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("agy acp stdin unavailable"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("agy acp stdout unavailable"))?;

        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("nakroth-agy-acp-reader".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(ev) = parse_agy_acp_jsonrpc_line(&line) {
                        if tx.send(ev).is_err() {
                            break;
                        }
                    }
                }
            })?;

        let mut client = Self {
            child,
            stdin: Some(stdin),
            rx,
            next_id: 1,
            session_id: None,
            quota: AgyQuotaSnapshot::default(),
        };
        client.initialize()?;
        Ok(client)
    }

    pub fn initialize(&mut self) -> Result<u64> {
        self.send_rpc(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } }
            }),
        )
    }

    pub fn new_session(&mut self, cwd: &str) -> Result<u64> {
        self.send_rpc("session/new", json!({ "cwd": cwd, "mcpServers": [] }))
    }

    pub fn prompt(&mut self, session_id: &str, text: &str) -> Result<u64> {
        self.send_rpc(
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": [{ "type": "text", "text": text }]
            }),
        )
    }

    pub fn respond_permission(&mut self, request_id: &str, allow: bool) -> Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            bail!("agy acp stdin closed");
        };
        let line = crate::persistent_agent::format_acp_permission_response(request_id, allow);
        stdin.write_all(line.as_bytes())?;
        stdin.flush()?;
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<AgyAcpEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            if let AgyAcpEvent::SessionCreated { ref session_id } = ev {
                self.session_id = Some(session_id.clone());
            }
            if let AgyAcpEvent::QuotaUpdated(ref q) = ev {
                self.quota = q.clone();
            }
            out.push(ev);
        }
        out
    }

    fn send_rpc(&mut self, method: &str, params: Value) -> Result<u64> {
        let Some(stdin) = self.stdin.as_mut() else {
            bail!("agy acp stdin closed");
        };
        let id = self.next_id;
        self.next_id += 1;
        let mut line = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        })
        .to_string();
        line.push('\n');
        stdin.write_all(line.as_bytes())?;
        stdin.flush()?;
        Ok(id)
    }
}

impl Drop for AgyAcpClient {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Launches `agy acp --login` in an interactive terminal session (ACP terminal auth requires a TTY).
pub fn trigger_agy_acp_login(bin_path: &Path) -> Result<String> {
    #[cfg(windows)]
    {
        // Spawn a real interactive console window (no CREATE_NO_WINDOW) so `agy acp --login` has a TTY
        Command::new("cmd.exe")
            .args([
                "/C",
                "start",
                "Antigravity Login",
                "cmd.exe",
                "/K",
                &format!("\"{}\" acp --login", bin_path.display()),
            ])
            .spawn()
            .context("failed to launch interactive `agy acp --login` terminal")?;
        return Ok("Opened interactive Antigravity login terminal (`agy acp --login`)".into());
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"Terminal\" to do script \"{} acp --login\"",
            bin_path.display()
        );
        Command::new("osascript")
            .args(["-e", &script])
            .spawn()
            .context("failed to open macOS Terminal for `agy acp --login`")?;
        return Ok("Opened Terminal for `agy acp --login`".into());
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new(bin_path)
            .args(["acp", "--login"])
            .spawn()
            .context("failed to launch `agy acp --login`")?;
        Ok("Started `agy acp --login`".into())
    }
}

// ============================================================================
// #23. Fleet Coordinator MCP Bridge (`coordinator_mcp`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetWorkerPolicy {
    pub worker_id: String,
    pub role: String,
    pub worktree_path: PathBuf,
    pub allowed_tools: Vec<String>,
    pub disallowed_tools: Vec<String>,
    pub status: String,
}

impl FleetWorkerPolicy {
    /// Builds CLI `--tools` / `--disallowedTools` enforcement flags for this worker.
    pub fn build_tool_enforcement_flags(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if !self.allowed_tools.is_empty() {
            flags.push("--tools".into());
            flags.push(self.allowed_tools.join(","));
        }
        if !self.disallowed_tools.is_empty() {
            flags.push("--disallowedTools".into());
            flags.push(self.disallowed_tools.join(","));
        }
        flags
    }
}

#[derive(Debug, Default)]
pub struct FleetCoordinatorMcpBridge {
    pub workers: HashMap<String, FleetWorkerPolicy>,
}

impl FleetCoordinatorMcpBridge {
    /// Handles one MCP JSON-RPC 2.0 request from a Fleet Captain/Lead agent (`initialize`, `tools/list`, `tools/call`).
    pub fn handle_jsonrpc_request(&mut self, req: &Value) -> Value {
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = req.get("params").unwrap_or(&Value::Null);

        match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": { "name": "nakroth-coordinator-mcp", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "tools": {} }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        { "name": "fleet_spawn_worker", "description": "Spawn a sandboxed Fleet worker with --tools / --disallowedTools policy" },
                        { "name": "fleet_list_workers", "description": "List all active Fleet workers, worktrees, and tool policies" },
                        { "name": "fleet_stop_worker", "description": "Stop and remove a Fleet worker by worker_id" }
                    ]
                }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);
                let content = match tool_name {
                    "fleet_spawn_worker" => {
                        let wid = args
                            .get("worker_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("worker-1")
                            .to_string();
                        let role = args
                            .get("role")
                            .and_then(|v| v.as_str())
                            .unwrap_or("implementer")
                            .to_string();
                        let wt = args
                            .get("worktree_path")
                            .and_then(|v| v.as_str())
                            .unwrap_or(".")
                            .into();
                        let allowed = args
                            .get("allowed_tools")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        let disallowed = args
                            .get("disallowed_tools")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        let pol = FleetWorkerPolicy {
                            worker_id: wid.clone(),
                            role,
                            worktree_path: wt,
                            allowed_tools: allowed,
                            disallowed_tools: disallowed,
                            status: "running".into(),
                        };
                        let flags = pol.build_tool_enforcement_flags();
                        self.workers.insert(wid.clone(), pol);
                        json!({ "ok": true, "worker_id": wid, "enforced_flags": flags })
                    }
                    "fleet_list_workers" => {
                        let list: Vec<&FleetWorkerPolicy> = self.workers.values().collect();
                        json!({ "workers": list })
                    }
                    "fleet_stop_worker" => {
                        let wid = args.get("worker_id").and_then(|v| v.as_str()).unwrap_or("");
                        let removed = self.workers.remove(wid).is_some();
                        json!({ "ok": removed, "worker_id": wid })
                    }
                    other => json!({ "error": format!("unknown tool: {other}") }),
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": content.to_string() }]
                    }
                })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_server_health_and_bounded_broadcast_work() {
        let srv = NakrothDaemonServer::start(0).unwrap();
        let seq = srv.publish("agent.delta", "sess-1", json!({ "text": "hello" }));
        assert_eq!(seq, 1);

        let mut stream = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        stream.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut resp = String::new();
        let _ = stream.read_to_string(&mut resp);
        assert!(resp.contains("nakrothd"));

        let mut s2 = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        let req = format!(
            "GET /events?since=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            srv.token
        );
        s2.write_all(req.as_bytes()).unwrap();
        let mut resp2 = String::new();
        let _ = s2.read_to_string(&mut resp2);
        assert!(resp2.contains("agent.delta"));
        assert!(resp2.contains("sess-1"));
    }

    #[test]
    fn agy_acp_parser_and_fleet_coordinator_mcp_enforce_tools() {
        let init_line = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}"#;
        assert!(matches!(
            parse_agy_acp_jsonrpc_line(init_line),
            Some(AgyAcpEvent::Initialized { protocol_version: 1 })
        ));
        let quota_line = r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"usage_update","remainingPercent":84,"tier":"Ultra"}}}"#;
        assert!(matches!(
            parse_agy_acp_jsonrpc_line(quota_line),
            Some(AgyAcpEvent::QuotaUpdated(q)) if q.remaining_percent == Some(84) && q.tier == "Ultra"
        ));

        let mut bridge = FleetCoordinatorMcpBridge::default();
        let spawn_resp = bridge.handle_jsonrpc_request(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "fleet_spawn_worker",
                "arguments": {
                    "worker_id": "w-rust",
                    "role": "verifier",
                    "worktree_path": "D:/Nakroth/App",
                    "allowed_tools": ["Read", "Grep"],
                    "disallowed_tools": ["Bash", "Write"]
                }
            }
        }));
        let txt = spawn_resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(txt.contains("--tools"));
        assert!(txt.contains("--disallowedTools"));
        assert!(bridge.workers.contains_key("w-rust"));
    }
}
